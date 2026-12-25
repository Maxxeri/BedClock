mod apps;
mod audio;
mod faces;
mod theme;
mod weather;

use audio::{list_sounds, play_sound, TONES};
use chrono::{Datelike, Local, Timelike};
use eframe::egui::{
    self, pos2, vec2, Align2, Color32, FontId, Rect, Stroke, StrokeKind,
};
use faces::{draw_face, FaceCtx, FACE_DESCS, FACE_NAMES};
use rodio::{OutputStream, Sink};
use serde::{Deserialize, Serialize};
use std::{
    fs,
    path::PathBuf,
    sync::mpsc,
    time::{Duration, Instant},
};
use theme::{
    alpha, cr, draw_arc, draw_capsule_bar, draw_icon, draw_toggle, draw_weather_art, glass_card,
    hue, tinted_pill, ACCENTS, ACCENT_NAMES, NIGHT_RED, SYSTEM_BLUE, SYSTEM_GOLD,
    SYSTEM_ORANGE, SYSTEM_PINK, SYSTEM_PURPLE, SYSTEM_TEAL,
};
use weather::{fetch_weather, WeatherData};

const DAYS: [&str; 7] = ["Mo", "Tu", "We", "Th", "Fr", "Sa", "Su"];
const LABELS: [&str; 5] = ["Alarm", "Wake Up", "Work", "Gym", "Nap"];

#[derive(Serialize, Deserialize, Clone)]
#[serde(default)]
struct Alarm {
    h: u32,
    m: u32,
    on: bool,
    days: [bool; 7],
    sound: String,
    label: String,
    sunrise: bool,
}

impl Default for Alarm {
    fn default() -> Self {
        Self {
            h: 7,
            m: 0,
            on: true,
            days: [false; 7],
            sound: TONES[0].into(),
            label: "Wake Up".into(),
            sunrise: true,
        }
    }
}

#[derive(Serialize, Deserialize)]
#[serde(default)]
struct Config {
    face: usize,
    alarms: Vec<Alarm>,
    dim: f32,
    color: usize,
    snooze: u64,
    quiet: f32,
    use_12h: bool,
    show_seconds: bool,
    fahrenheit: bool,
    auto_night: bool,
    night_start: u32,
    night_end: u32,
    lamp_mode: usize,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            face: 0,
            alarms: Vec::new(),
            dim: 0.0,
            color: 1,
            snooze: 10,
            quiet: 0.15,
            use_12h: false,
            show_seconds: true,
            fahrenheit: false,
            auto_night: true,
            night_start: 22,
            night_end: 7,
            lamp_mode: 1,
        }
    }
}

#[derive(PartialEq, Clone, Copy, Debug)]
enum Page {
    Home,
    Clock,
    Alarms,
    Weather,
    Faces,
    Quick,
    Settings,
    Night,
    Menu,
    Timer,
    Apps,
}

#[derive(Clone, Copy)]
enum TimerState {
    Idle,
    Running { end: Instant, total: Duration },
    Paused { left: Duration, total: Duration },
}

struct App {
    dir: PathBuf,
    cfg: Config,
    page: Page,
    weather: WeatherData,
    rx: Option<mpsc::Receiver<WeatherData>>,
    fetched: Option<Instant>,
    audio: Option<(OutputStream, Sink)>,
    ringing: Option<Alarm>,
    last_min: u32,
    snooze: Option<(Instant, Alarm)>,
    press: Option<egui::Pos2>,
    preview: usize,
    edit: Option<(Option<usize>, Alarm, u8)>,
    drag: f32,
    anim: (egui::Vec2, Instant),
    timer_state: TimerState,
    fx: Option<rodio::OutputStream>,
    timer_min: u64,
    apps: Vec<(apps::AppEntry, Option<egui::TextureHandle>)>,
    apps_rx: Option<mpsc::Receiver<Vec<apps::AppEntry>>>,
}

impl App {
    fn new(dir: PathBuf) -> Self {
        let cfg: Config = fs::read(dir.join("config.json"))
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default();
        let weather = fs::read(dir.join("weather_cache.json"))
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default();
        let preview = cfg.face % FACE_NAMES.len();
        Self {
            dir,
            cfg,
            page: Page::Clock,
            weather,
            rx: None,
            fetched: None,
            audio: None,
            ringing: None,
            last_min: 99,
            snooze: None,
            press: None,
            preview,
            edit: None,
            drag: 0.0,
            anim: (egui::Vec2::ZERO, Instant::now()),
            timer_state: TimerState::Idle,
            fx: None,
            timer_min: 5,
            apps: Vec::new(),
            apps_rx: None,
        }
    }

    fn store(&self) {
        if let Ok(b) = serde_json::to_vec(&self.cfg) {
            let _ = fs::write(self.dir.join("config.json"), b);
        }
    }

    fn store_weather(&self) {
        if self.weather.loaded {
            if let Ok(b) = serde_json::to_vec(&self.weather) {
                let _ = fs::write(self.dir.join("weather_cache.json"), b);
            }
        }
    }

    fn accent(&self) -> Color32 {
        ACCENTS[self.cfg.color % ACCENTS.len()]
    }

    fn snooze_minutes(&self) -> u64 {
        if self.cfg.snooze == 0 {
            10
        } else {
            self.cfg.snooze.clamp(1, 30)
        }
    }

    fn is_night_hours(&self) -> bool {
        let h = Local::now().hour();
        if self.cfg.night_start > self.cfg.night_end {
            h >= self.cfg.night_start || h < self.cfg.night_end
        } else {
            h >= self.cfg.night_start && h < self.cfg.night_end
        }
    }

    fn effective_face(&self) -> usize {
        if self.cfg.face == 5 || (self.cfg.auto_night && self.is_night_hours()) {
            if self.cfg.face == 5 {
                5
            } else {
                // Keep chosen face layout, only shift shader mood to calm midnight/crimson if on Night
                self.cfg.face % FACE_NAMES.len()
            }
        } else {
            self.cfg.face % FACE_NAMES.len()
        }
    }

    fn play(&mut self, name: &str) {
        self.audio = None;
        let vol = (1.0 - self.cfg.quiet).clamp(0.08, 1.0);
        self.audio = play_sound(&self.dir, name, vol);
    }

    fn ring(&mut self, a: Alarm) {
        self.play(&a.sound);
        self.ringing = Some(a);
    }

    fn format_clock(&self, h24: u32, m: u32) -> String {
        if self.cfg.use_12h {
            let ap = if h24 >= 12 { "PM" } else { "AM" };
            let h = match h24 % 12 {
                0 => 12,
                v => v,
            };
            format!("{h}:{m:02} {ap}")
        } else {
            format!("{h24:02}:{m:02}")
        }
    }

    /// Computes minutes until the next firing of an enabled alarm.
    fn minutes_until(a: &Alarm) -> Option<u32> {
        if !a.on {
            return None;
        }
        let now = Local::now();
        let now_min = now.hour() * 60 + now.minute();
        let today = now.weekday().num_days_from_monday() as usize;
        let alarm_min = a.h * 60 + a.m;
        let repeats = a.days.iter().any(|&d| d);
        if !repeats {
            return Some(if alarm_min > now_min {
                alarm_min - now_min
            } else {
                1440 - now_min + alarm_min
            });
        }
        for offset in 0..7u32 {
            let d = (today + offset as usize) % 7;
            if a.days[d] {
                if offset == 0 && alarm_min > now_min {
                    return Some(alarm_min - now_min);
                } else if offset > 0 {
                    return Some(offset * 1440 + alarm_min - now_min);
                }
            }
        }
        None
    }

    fn next_alarm_info(&self) -> (Option<String>, Option<String>, Option<u32>) {
        let best = self
            .cfg
            .alarms
            .iter()
            .filter_map(|a| Self::minutes_until(a).map(|mins| (mins, a)))
            .min_by_key(|(mins, _)| *mins);
        match best {
            Some((mins, a)) => {
                let eta = if mins < 60 {
                    format!("in {}m", mins.max(1))
                } else {
                    format!("in {}h {}m", mins / 60, mins % 60)
                };
                let sr = if a.sunrise && mins <= 10 {
                    Some(mins)
                } else {
                    None
                };
                (Some(self.format_clock(a.h, a.m)), Some(eta), sr)
            }
            None => (None, None, None),
        }
    }

    fn timer_remaining(&self) -> Duration {
        match self.timer_state {
            TimerState::Idle => Duration::from_secs(self.timer_min * 60),
            TimerState::Running { end, .. } => end.saturating_duration_since(Instant::now()),
            TimerState::Paused { left, .. } => left,
        }
    }

    fn timer_fraction(&self) -> f32 {
        match self.timer_state {
            TimerState::Idle => 1.0,
            TimerState::Running { end, total } => {
                let rem = end.saturating_duration_since(Instant::now()).as_secs_f32();
                (rem / total.as_secs_f32().max(1.0)).clamp(0.0, 1.0)
            }
            TimerState::Paused { left, total } => {
                (left.as_secs_f32() / total.as_secs_f32().max(1.0)).clamp(0.0, 1.0)
            }
        }
    }

    fn timer_pill_text(&self) -> Option<String> {
        match self.timer_state {
            TimerState::Idle => None,
            TimerState::Running { .. } | TimerState::Paused { .. } => {
                let secs = self.timer_remaining().as_secs();
                Some(format!("{:02}:{:02}", secs / 60, secs % 60))
            }
        }
    }

    fn goto(&mut self, page: Page, from: egui::Vec2) {
        if self.page != page {
            if self.page == Page::Alarms && page != Page::Alarms {
                self.audio = None;
            }
            self.page = page;
            self.anim = (from, Instant::now());
        }
    }

    fn tick(&mut self) {
        if let TimerState::Running { end, .. } = self.timer_state {
            if Instant::now() >= end {
                self.timer_state = TimerState::Idle;
                self.ring(Alarm {
                    h: 0,
                    m: 0,
                    on: false,
                    days: [false; 7],
                    sound: TONES[2].into(),
                    label: "Timer Done".into(),
                    sunrise: true,
                });
            }
        }

        let now = Local::now();
        if now.minute() != self.last_min {
            self.last_min = now.minute();
            let day = now.weekday().num_days_from_monday() as usize;
            let mut due = None;
            for a in &mut self.cfg.alarms {
                if a.on
                    && a.h == now.hour()
                    && a.m == now.minute()
                    && (a.days == [false; 7] || a.days[day])
                {
                    due = Some(a.clone());
                    if a.days == [false; 7] {
                        a.on = false;
                    }
                }
            }
            if let Some(a) = due {
                self.store();
                self.ring(a);
            }
        }

        if self.snooze.as_ref().is_some_and(|s| Instant::now() >= s.0) {
            if let Some((_, a)) = self.snooze.take() {
                self.ring(a);
            }
        }

        if self.fetched.map_or(true, |t| t.elapsed() > Duration::from_secs(1800)) {
            self.fetched = Some(Instant::now());
            let (tx, rx) = mpsc::channel();
            self.rx = Some(rx);
            std::thread::spawn(move || {
                let _ = tx.send(fetch_weather());
            });
        }
        if let Some(w) = self.rx.as_ref().and_then(|r| r.try_recv().ok()) {
            if w.loaded || !self.weather.loaded {
                self.weather = w;
                self.store_weather();
            }
            self.rx = None;
        }
    }

    fn gestures(&mut self, ctx: &egui::Context) {
        for e in ctx.input(|i| i.events.clone()) {
            let egui::Event::PointerButton { pos, pressed, .. } = e else {
                continue;
            };
            if pressed {
                self.press = Some(pos);
                continue;
            }
            let Some(start) = self.press.take() else {
                continue;
            };
            let d = pos - start;
            if self.ringing.is_some() || self.edit.is_some() {
                continue;
            }
            if d.length() < 58.0 {
                // A short drag glides back instead of snapping
                if matches!(self.page, Page::Home | Page::Clock | Page::Alarms | Page::Weather)
                    && d.x.abs() > 8.0
                    && d.x.abs() > d.y.abs()
                {
                    let sw = ctx.screen_rect().width().max(1.0);
                    self.anim = (vec2(d.x * 0.42 / sw, 0.0), Instant::now());
                }
                continue;
            }
            use Page::*;
            let across = d.x.abs() > d.y.abs();
            let sw = ctx.screen_rect().width().max(1.0);
            let from = if across {
                vec2(-d.x.signum() * (1.0 - (d.x.abs() * 0.55 / sw).min(0.85)), 0.0)
            } else {
                vec2(0.0, -d.y.signum())
            };
            let next = match (&self.page, across, d.x < 0.0, d.y < 0.0) {
                (Home, true, true, _) => Clock,
                (Clock, true, false, _) => Home,
                (Clock, true, true, _) => Alarms,
                (Alarms, true, false, _) => Clock,
                (Alarms, true, true, _) => Weather,
                (Weather, true, false, _) => Alarms,
                (Weather, true, true, _) => Timer,
                (Timer, true, false, _) => Weather,
                (Timer, true, true, _) => Home,
                (Faces, true, left, _) => {
                    self.preview = (self.preview + if left { 1 } else { FACE_NAMES.len() - 1 })
                        % FACE_NAMES.len();
                    Faces
                }
                (Clock, false, _, false) => Quick,
                (Clock, false, _, true) => Settings,
                (Quick, false, _, true) | (Settings, false, _, false) => Clock,
                (Menu, false, _, false) => Clock,
                (Timer, false, _, false) => Clock,
                _ => continue,
            };
            if next != Alarms && self.page == Alarms {
                self.audio = None;
            }
            self.page = next;
            self.anim = (from, Instant::now());
        }
    }

    fn face_ctx(&self, compact: bool) -> FaceCtx<'_> {
        let (next_alarm, next_alarm_in, _) = self.next_alarm_info();
        FaceCtx {
            weather: &self.weather,
            next_alarm,
            next_alarm_in,
            accent: self.accent(),
            use_12h: self.cfg.use_12h,
            show_seconds: self.cfg.show_seconds,
            fahrenheit: self.cfg.fahrenheit,
            timer_text: self.timer_pill_text(),
            compact,
        }
    }

    /// Small home button in its own strip, so it never covers page content.
    fn draw_dock(&mut self, ui: &mut egui::Ui, screen: Rect) {
        let c = pos2(screen.center().x, screen.bottom() - 22.0);
        let target = if self.page == Page::Home { Page::Clock } else { Page::Home };
        ui.painter().circle_filled(c, 18.0, Color32::from_rgb(32, 33, 36));
        draw_icon(ui.painter(), c, if target == Page::Home { "Home" } else { "Clock" }, Color32::WHITE, 17.0);
        if ui.interact(Rect::from_center_size(c, vec2(72.0, 44.0)), ui.id().with("nav"), egui::Sense::click()).clicked() {
            self.goto(target, vec2(0.0, 0.2));
        }
    }

    fn draw_page_dots(&self, ui: &egui::Ui, screen: Rect, active: usize) {
        let n = 4usize;
        let spacing = 18.0;
        let y = screen.bottom() - 14.0;
        let pill_w = n as f32 * spacing + 26.0;
        let pill_r = Rect::from_center_size(pos2(screen.center().x, y), vec2(pill_w, 18.0));
        let p = ui.painter();
        p.rect_filled(pill_r, cr(9.0), Color32::from_black_alpha(75));
        p.rect_stroke(pill_r, cr(9.0), Stroke::new(1.0, alpha(Color32::WHITE, 0.12)), StrokeKind::Inside);

        for i in 0..n {
            let x = screen.center().x + (i as f32 - (n - 1) as f32 / 2.0) * spacing;
            let wide = ui.ctx().animate_bool_responsive(egui::Id::new(("nav_dot", i)), i == active);
            let dot = Rect::from_center_size(pos2(x, y), vec2(6.0 + 10.0 * wide, 6.0));
            let col = alpha(Color32::WHITE, 0.32 + 0.68 * wide);
            p.rect_filled(dot, cr(3.0), col);
        }
    }

    /// Reusable frosted glass capsule slider with icon & percentage label.
    fn capsule_slider(
        &self,
        ui: &mut egui::Ui,
        id: &str,
        rect: Rect,
        value: &mut f32,
        icon_name: &str,
        fill_col: Color32,
    ) -> bool {
        let resp = ui.interact(rect, ui.id().with(id), egui::Sense::click_and_drag());
        let mut changed = false;
        if (resp.dragged() || resp.clicked()) && rect.width() > 1.0 {
            if let Some(pos) = resp.interact_pointer_pos() {
                let next = ((pos.x - rect.left()) / rect.width()).clamp(0.08, 1.0);
                if (next - *value).abs() > 0.002 {
                    *value = next;
                    changed = true;
                }
            }
        }
        let p = ui.painter();
        let rad = cr(rect.height() * 0.5);
        p.rect_filled(rect, rad, alpha(Color32::WHITE, 0.12));
        let fill_w = (rect.width() * value.clamp(0.08, 1.0)).max(rect.height());
        let fill_r = Rect::from_min_size(rect.left_top(), vec2(fill_w, rect.height()));
        p.rect_filled(fill_r, rad, alpha(fill_col, 0.88));
        p.rect_stroke(rect, rad, Stroke::new(1.0, alpha(Color32::WHITE, 0.18)), StrokeKind::Inside);

        let ic_col = if *value > 0.16 {
            Color32::from_rgb(20, 24, 34)
        } else {
            Color32::WHITE
        };
        draw_icon(
            p,
            pos2(rect.left() + rect.height() * 0.52, rect.center().y),
            icon_name,
            ic_col,
            rect.height() * 0.44,
        );
        p.text(
            pos2(rect.right() - 16.0, rect.center().y),
            Align2::RIGHT_CENTER,
            format!("{:.0}%", *value * 100.0),
            FontId::proportional((rect.height() * 0.34).clamp(12.0, 16.0)),
            Color32::WHITE,
        );
        changed
    }

    /// Apple HomeView / visionOS frosted Control Center sheet (Quick top / Display bottom).
    fn draw_sheet(&mut self, ui: &mut egui::Ui, r: Rect, left: f32, top: bool) {
        let now = Local::now();
        // Background clock visible softly beneath darkened overlay
        let fc = self.face_ctx(false);
        draw_face(ui, r.shrink(20.0), self.effective_face(), &fc);
        ui.painter()
            .rect_filled(r, cr(0.0), Color32::from_black_alpha((165.0 * (1.0 - left)) as u8));

        let sheet_w = (r.width() - 32.0).min(620.0);
        let sheet_h = if top {
            (r.height() * 0.56).clamp(210.0, 290.0)
        } else {
            (r.height() * 0.52).clamp(196.0, 270.0)
        };
        let target_y = if top {
            r.top() + 14.0
        } else {
            r.bottom() - sheet_h - 14.0
        };
        let y = if top {
            target_y - (sheet_h + 40.0) * left
        } else {
            target_y + (sheet_h + 40.0) * left
        };
        let panel = Rect::from_min_size(pos2(r.center().x - sheet_w * 0.5, y), vec2(sheet_w, sheet_h));

        if ui
            .interact(r, ui.id().with("sheet_dismiss"), egui::Sense::click())
            .clicked()
        {
            self.goto(Page::Clock, vec2(0.0, if top { -1.0 } else { 1.0 }));
        }
        // Absorb clicks on sheet itself
        ui.interact(panel, ui.id().with("sheet_body"), egui::Sense::click());

        let p = ui.painter();
        glass_card(p, panel, 32.0, None, 1.35);

        // Grab handle pill
        let handle_y = if top { panel.bottom() - 10.0 } else { panel.top() + 10.0 };
        p.rect_filled(
            Rect::from_center_size(pos2(panel.center().x, handle_y), vec2(44.0, 4.0)),
            cr(2.0),
            alpha(Color32::WHITE, 0.34),
        );

        let inner = panel.shrink2(vec2(20.0, 20.0));
        // Header strip
        let title = if top { "Control Center" } else { "Display & Ambient" };
        p.text(
            pos2(inner.left() + 4.0, inner.top() + 12.0),
            Align2::LEFT_CENTER,
            title,
            FontId::proportional(17.0),
            Color32::WHITE,
        );
        p.text(
            pos2(inner.right() - 4.0, inner.top() + 12.0),
            Align2::RIGHT_CENTER,
            format!(
                "{}  ·  {}",
                self.format_clock(now.hour(), now.minute()),
                if self.weather.loaded {
                    self.weather.format_temp(self.weather.temp_c, self.cfg.fahrenheit)
                } else {
                    "--°".into()
                }
            ),
            FontId::proportional(14.0),
            alpha(Color32::WHITE, 0.65),
        );

        // Quick action tiles row
        let tiles: Vec<(&str, &str, Color32, bool)> = if top {
            vec![
                ("Alarms", "Alarms", SYSTEM_ORANGE, false),
                ("Timer", "Timer", SYSTEM_PINK, !matches!(self.timer_state, TimerState::Idle)),
                ("Weather", "Weather", SYSTEM_BLUE, false),
                ("Night", "Lamp", SYSTEM_PURPLE, false),
            ]
        } else {
            vec![
                ("Faces", "Faces", SYSTEM_BLUE, false),
                ("Clock", if self.cfg.use_12h { "12-Hour" } else { "24-Hour" }, SYSTEM_TEAL, self.cfg.use_12h),
                ("Bright", if self.cfg.show_seconds { "Sec On" } else { "Sec Off" }, SYSTEM_GOLD, self.cfg.show_seconds),
                ("More", "Settings", Color32::from_rgb(150, 160, 180), false),
            ]
        };

        let tile_y = inner.top() + 34.0;
        let gap = 12.0;
        let tile_h = (inner.height() * 0.40).clamp(64.0, 92.0);
        let tile_w = (inner.width() - gap * (tiles.len() as f32 - 1.0)) / tiles.len() as f32;

        for (i, (ic, label, col, active)) in tiles.into_iter().enumerate() {
            let tr = Rect::from_min_size(
                pos2(inner.left() + i as f32 * (tile_w + gap), tile_y),
                vec2(tile_w, tile_h),
            );
            let p = ui.painter();
            if active {
                tinted_pill(p, tr, 20.0, col, true);
            } else {
                p.rect_filled(tr, cr(20.0), alpha(Color32::WHITE, 0.09));
                p.rect_stroke(tr, cr(20.0), Stroke::new(1.0, alpha(Color32::WHITE, 0.14)), StrokeKind::Inside);
                p.circle_filled(
                    pos2(tr.center().x, tr.center().y - tile_h * 0.12),
                    (tile_h * 0.24).clamp(14.0, 22.0),
                    alpha(col, 0.24),
                );
            }
            let ic_col = if active { Color32::WHITE } else { col };
            draw_icon(
                p,
                pos2(tr.center().x, tr.center().y - tile_h * 0.12),
                ic,
                ic_col,
                (tile_h * 0.26).clamp(15.0, 22.0),
            );
            p.text(
                pos2(tr.center().x, tr.bottom() - tile_h * 0.20),
                Align2::CENTER_CENTER,
                label,
                FontId::proportional((tile_h * 0.18).clamp(12.0, 15.0)),
                Color32::WHITE,
            );
            if ui
                .interact(tr, ui.id().with(("sheet_tile", label, top)), egui::Sense::click())
                .clicked()
            {
                match label {
                    "Alarms" => self.goto(Page::Alarms, vec2(0.0, 0.15)),
                    "Timer" => self.goto(Page::Timer, vec2(0.0, 0.15)),
                    "Weather" => self.goto(Page::Weather, vec2(0.0, 0.15)),
                    "Lamp" => self.goto(Page::Night, vec2(0.0, 0.1)),
                    "Faces" => {
                        self.preview = self.cfg.face % FACE_NAMES.len();
                        self.goto(Page::Faces, vec2(0.0, 0.15));
                    }
                    "12-Hour" | "24-Hour" => {
                        self.cfg.use_12h = !self.cfg.use_12h;
                        self.store();
                    }
                    "Sec On" | "Sec Off" => {
                        self.cfg.show_seconds = !self.cfg.show_seconds;
                        self.store();
                    }
                    _ => self.goto(Page::Menu, vec2(0.0, 0.15)),
                }
            }
        }

        // Brightness + Volume capsule sliders side by side
        let sl_y = tile_y + tile_h + 14.0;
        let sl_h = (inner.bottom() - sl_y - 12.0).clamp(36.0, 48.0);
        let sl_w = (inner.width() - gap) * 0.5;
        let bright_r = Rect::from_min_size(pos2(inner.left(), sl_y), vec2(sl_w, sl_h));
        let vol_r = Rect::from_min_size(pos2(inner.left() + sl_w + gap, sl_y), vec2(sl_w, sl_h));

        let mut bright = (1.0 - self.cfg.dim).clamp(0.10, 1.0);
        if self.capsule_slider(ui, "cc_bright", bright_r, &mut bright, "Bright", Color32::from_rgb(245, 240, 224)) {
            self.cfg.dim = (1.0 - bright).clamp(0.0, 0.88);
            self.store();
        }
        let mut vol = (1.0 - self.cfg.quiet).clamp(0.10, 1.0);
        if self.capsule_slider(ui, "cc_vol", vol_r, &mut vol, "Volume", SYSTEM_TEAL) {
            self.cfg.quiet = (1.0 - vol).clamp(0.0, 0.92);
            self.store();
        }
    }

    /// Smart Clock style shortcut grid: round icons on black.
    fn draw_home(&mut self, ui: &mut egui::Ui, r: Rect) {
        let items = [("Alarms", Page::Alarms), ("Timer", Page::Timer), ("Weather", Page::Weather), ("Faces", Page::Faces),
            ("Night", Page::Night), ("Apps", Page::Apps), ("Controls", Page::Quick), ("More", Page::Menu)];
        let (cw, ch) = (r.width() / 4.0, r.height() / 2.0);
        let rad = (cw.min(ch) * 0.28).min(56.0);
        for (i, (name, page)) in items.into_iter().enumerate() {
            let cell = Rect::from_min_size(r.min + vec2((i % 4) as f32 * cw, (i / 4) as f32 * ch), vec2(cw, ch)).shrink(8.0);
            let c = cell.center() - vec2(0.0, 12.0);
            let p = ui.painter();
            p.circle_filled(c, rad, Color32::from_rgb(32, 33, 36));
            if name == "Apps" {
                for k in 0..9 {
                    p.circle_filled(c + vec2((k % 3) as f32 - 1.0, (k / 3) as f32 - 1.0) * rad * 0.34, rad * 0.09, self.accent());
                }
            } else {
                let icon = if name == "Controls" { "Bright" } else { name };
                draw_icon(p, c, icon, hue(icon), rad * 0.8);
            }
            p.text(c + vec2(0.0, rad + 18.0), Align2::CENTER_CENTER, name, FontId::proportional(15.0), Color32::WHITE);
            if ui.interact(cell, ui.id().with(("home", name)), egui::Sense::click()).clicked() {
                if page == Page::Apps {
                    self.open_apps();
                }
                self.goto(page, vec2(0.0, 0.2));
            }
        }
    }

    fn open_apps(&mut self) {
        let (tx, rx) = mpsc::channel();
        self.apps_rx = Some(rx);
        std::thread::spawn(move || {
            let _ = tx.send(apps::list());
        });
    }

    fn draw_apps(&mut self, ui: &mut egui::Ui, r: Rect) {
        if let Some(list) = self.apps_rx.as_ref().and_then(|x| x.try_recv().ok()) {
            self.apps = list.into_iter().map(|a| {
                let tex = (a.icon.len() == 96 * 96 * 4).then(|| ui.ctx().load_texture(&a.pkg, egui::ColorImage::from_rgba_unmultiplied([96, 96], &a.icon), Default::default()));
                (a, tex)
            }).collect();
            self.apps_rx = None;
        }
        let r = r.shrink(14.0);
        ui.painter().text(r.left_top(), Align2::LEFT_TOP, "All apps", FontId::proportional(24.0), Color32::WHITE);
        if self.apps.is_empty() {
            let msg = if self.apps_rx.is_some() { "Loading…" } else { "No apps found" };
            ui.painter().text(r.center(), Align2::CENTER_CENTER, msg, FontId::proportional(16.0), Color32::GRAY);
            return;
        }
        let list = Rect::from_min_max(pos2(r.left(), r.top() + 40.0), r.max);
        let cols = (list.width() / 128.0).floor().max(3.0) as usize;
        let cw = list.width() / cols as f32;
        ui.scope_builder(egui::UiBuilder::new().max_rect(list), |ui| {
            egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                ui.spacing_mut().item_spacing = vec2(0.0, 6.0);
                for row in self.apps.chunks(cols) {
                    ui.horizontal(|ui| {
                        for (app, tex) in row {
                            let (cell, resp) = ui.allocate_exact_size(vec2(cw, 112.0), egui::Sense::click());
                            let c = pos2(cell.center().x, cell.top() + 42.0);
                            match tex {
                                Some(t) => egui::Image::new(t).paint_at(ui, Rect::from_center_size(c, vec2(68.0, 68.0))),
                                None => { ui.painter().circle_filled(c, 34.0, Color32::DARK_GRAY); }
                            }
                            let mut name: String = app.label.chars().take(14).collect();
                            if name.len() < app.label.len() { name.push('…'); }
                            ui.painter().text(pos2(c.x, cell.top() + 94.0), Align2::CENTER_CENTER, name, FontId::proportional(13.0), Color32::WHITE);
                            if resp.clicked() {
                                apps::launch(&app.pkg, &app.class);
                            }
                        }
                    });
                }
            });
        });
    }

    /// Rich Apple Weather + Xiaomi ambient forecast view.
    fn draw_weather(&mut self, ui: &mut egui::Ui, r: Rect) {
        let pad = (r.width().min(r.height()) * 0.035).clamp(12.0, 24.0);
        let dock_space = 4.0;
        let area = Rect::from_min_max(
            pos2(r.left() + pad, r.top() + pad * 0.8),
            pos2(r.right() - pad, r.bottom() - dock_space),
        );
        let landscape = area.width() > area.height() * 1.15;

        // Top bar: City + Refresh pill
        let ref_r = Rect::from_center_size(pos2(area.center().x, area.top() + 18.0), vec2(38.0, 38.0));
        glass_card(ui.painter(), ref_r, 19.0, None, 0.85);
        draw_icon(ui.painter(), ref_r.center(), "Refresh", Color32::WHITE, 16.0);
        if ui.interact(ref_r, ui.id().with("w_ref"), egui::Sense::click()).clicked() {
            self.fetched = None;
        }

        if !self.weather.loaded {
            let p = ui.painter();
            draw_weather_art(p, area.center() - vec2(0.0, 34.0), 82.0, 2, false);
            p.text(
                area.center() + vec2(0.0, 36.0),
                Align2::CENTER_CENTER,
                &self.weather.status,
                FontId::proportional(24.0),
                Color32::WHITE,
            );
            return;
        }

        // Split hero and hourly panel
        let hero_h = if landscape { area.height() * 0.50 } else { area.height() * 0.48 };
        let hero = Rect::from_min_size(area.left_top(), vec2(area.width(), hero_h));
        let forecast_r = Rect::from_min_max(pos2(area.left(), hero.bottom() + 10.0), area.max);

        let p = ui.painter();
        let art_sz = (hero.height() * 0.62).clamp(64.0, 118.0);
        if landscape {
            let ax = hero.left() + art_sz * 0.62;
            draw_weather_art(p, pos2(ax, hero.center().y), art_sz, self.weather.code, !self.weather.is_day);
            let tx = ax + art_sz * 0.72;
            p.text(
                pos2(tx, hero.top() + hero.height() * 0.16),
                Align2::LEFT_CENTER,
                &self.weather.city,
                FontId::proportional(20.0),
                alpha(Color32::WHITE, 0.85),
            );
            p.text(
                pos2(tx, hero.center().y + 2.0),
                Align2::LEFT_CENTER,
                self.weather.format_temp(self.weather.temp_c, self.cfg.fahrenheit),
                FontId::proportional((hero.height() * 0.52).clamp(44.0, 86.0)),
                Color32::WHITE,
            );
            p.text(
                pos2(tx, hero.bottom() - hero.height() * 0.14),
                Align2::LEFT_CENTER,
                format!(
                    "{}   ·   H {}  L {}",
                    self.weather.sky,
                    self.weather.format_temp(self.weather.high_c, self.cfg.fahrenheit),
                    self.weather.format_temp(self.weather.low_c, self.cfg.fahrenheit)
                ),
                FontId::proportional(15.0),
                alpha(Color32::WHITE, 0.72),
            );

            // Right side mini stat pills (Feels / Humidity / Wind)
            let stats = [
                ("Feels Like", format!("{}{}", self.weather.format_temp(self.weather.feels_c, self.cfg.fahrenheit), WeatherData::unit_label(self.cfg.fahrenheit))),
                ("Humidity", format!("{}%", self.weather.humidity)),
                ("Wind", format!("{:.0} km/h", self.weather.wind_kmh)),
            ];
            let sw = (hero.width() * 0.28).clamp(130.0, 210.0);
            let sh = (hero.height() * 0.26).clamp(34.0, 44.0);
            for (i, (k, v)) in stats.into_iter().enumerate() {
                let sr = Rect::from_min_size(
                    pos2(hero.right() - sw, hero.top() + 34.0 + i as f32 * (sh + 8.0)),
                    vec2(sw, sh),
                );
                if sr.bottom() <= hero.bottom() + 4.0 {
                    glass_card(p, sr, 14.0, None, 0.75);
                    p.text(pos2(sr.left() + 14.0, sr.center().y), Align2::LEFT_CENTER, k, FontId::proportional(13.0), alpha(Color32::WHITE, 0.6));
                    p.text(pos2(sr.right() - 14.0, sr.center().y), Align2::RIGHT_CENTER, v, FontId::proportional(14.0), Color32::WHITE);
                }
            }
        } else {
            p.text(pos2(hero.center().x, hero.top() + 16.0), Align2::CENTER_CENTER, &self.weather.city, FontId::proportional(20.0), alpha(Color32::WHITE, 0.88));
            draw_weather_art(p, pos2(hero.center().x, hero.top() + hero.height() * 0.34), art_sz, self.weather.code, !self.weather.is_day);
            p.text(pos2(hero.center().x, hero.top() + hero.height() * 0.66), Align2::CENTER_CENTER, self.weather.format_temp(self.weather.temp_c, self.cfg.fahrenheit), FontId::proportional(64.0), Color32::WHITE);
            p.text(
                pos2(hero.center().x, hero.bottom() - 18.0),
                Align2::CENTER_CENTER,
                format!(
                    "{}  ·  H {} L {}  ·  {}% RH",
                    self.weather.sky,
                    self.weather.format_temp(self.weather.high_c, self.cfg.fahrenheit),
                    self.weather.format_temp(self.weather.low_c, self.cfg.fahrenheit),
                    self.weather.humidity
                ),
                FontId::proportional(14.0),
                alpha(Color32::WHITE, 0.72),
            );
        }

        // Bottom Frosted Hourly Forecast + Range Bar
        glass_card(ui.painter(), forecast_r, 26.0, Some(SYSTEM_BLUE), 0.90);
        let p = ui.painter();
        let fi = forecast_r.shrink2(vec2(18.0, 14.0));

        // High/Low Day Range Bar at top of panel
        let range_lbl_y = fi.top() + 10.0;
        p.text(pos2(fi.left(), range_lbl_y), Align2::LEFT_CENTER, "NEXT 12 HOURS", FontId::proportional(12.0), alpha(Color32::WHITE, 0.58));
        let bar_w = (fi.width() * 0.36).clamp(90.0, 220.0);
        let bar_r = Rect::from_center_size(pos2(fi.right() - bar_w * 0.5 - 38.0, range_lbl_y), vec2(bar_w, 6.0));
        let span = (self.weather.high_c - self.weather.low_c).max(1.0);
        let cur_frac = ((self.weather.temp_c - self.weather.low_c) / span).clamp(0.0, 1.0);
        p.text(
            pos2(bar_r.left() - 8.0, range_lbl_y),
            Align2::RIGHT_CENTER,
            self.weather.format_temp(self.weather.low_c, self.cfg.fahrenheit),
            FontId::proportional(12.0),
            alpha(Color32::WHITE, 0.65),
        );
        p.text(
            pos2(bar_r.right() + 8.0, range_lbl_y),
            Align2::LEFT_CENTER,
            self.weather.format_temp(self.weather.high_c, self.cfg.fahrenheit),
            FontId::proportional(12.0),
            Color32::WHITE,
        );
        draw_capsule_bar(p, bar_r, 0.0, 1.0, SYSTEM_BLUE, SYSTEM_ORANGE);
        p.circle_filled(pos2(bar_r.left() + bar_r.width() * cur_frac, bar_r.center().y), 5.0, Color32::WHITE);

        // Hourly sparkline + columns
        let count = self.weather.hourly.len().min(if landscape { 10 } else { 6 });
        if count >= 2 {
            let strip = Rect::from_min_max(pos2(fi.left(), fi.top() + 28.0), fi.max);
            let min_t = self.weather.hourly.iter().take(count).map(|h| h.temp_c).fold(f32::INFINITY, f32::min);
            let max_t = self.weather.hourly.iter().take(count).map(|h| h.temp_c).fold(f32::NEG_INFINITY, f32::max);
            let t_span = (max_t - min_t).max(2.0);
            let cw = strip.width() / count as f32;
            let curve_top = strip.top() + strip.height() * 0.44;
            let curve_bot = strip.bottom() - strip.height() * 0.24;

            let mut pts = Vec::with_capacity(count);
            for (i, hp) in self.weather.hourly.iter().take(count).enumerate() {
                let cx = strip.left() + cw * (i as f32 + 0.5);
                let norm = (hp.temp_c - min_t) / t_span;
                let cy = curve_bot - norm * (curve_bot - curve_top).max(12.0);
                pts.push(pos2(cx, cy));

                p.text(
                    pos2(cx, strip.top() + 6.0),
                    Align2::CENTER_CENTER,
                    &hp.hour_label,
                    FontId::proportional(12.0),
                    alpha(Color32::WHITE, if i == 0 { 1.0 } else { 0.60 }),
                );
                draw_weather_art(p, pos2(cx, strip.top() + 28.0), 22.0, hp.code, !self.weather.is_day);
                p.text(
                    pos2(cx, strip.bottom() - 8.0),
                    Align2::CENTER_CENTER,
                    self.weather.format_temp(hp.temp_c, self.cfg.fahrenheit),
                    FontId::proportional(13.5),
                    Color32::WHITE,
                );
            }
            p.add(egui::Shape::line(pts.clone(), Stroke::new(2.5, alpha(SYSTEM_GOLD, 0.85))));
            for (i, pt) in pts.into_iter().enumerate() {
                p.circle_filled(pt, if i == 0 { 4.5 } else { 3.0 }, if i == 0 { Color32::WHITE } else { SYSTEM_GOLD });
            }
        }
    }

    /// Frosted glass Xiaomi + Apple Alarms page with 3-step editor.
    fn draw_alarms(&mut self, ui: &mut egui::Ui, r: Rect) {
        if self.edit.is_some() {
            self.draw_alarm_editor(ui, r);
            return;
        }
        let pad = (r.width().min(r.height()) * 0.032).clamp(12.0, 22.0);
        let dock_space = (r.height() * 0.115).clamp(52.0, 68.0);
        let area = Rect::from_min_max(
            pos2(r.left() + pad, r.top() + pad * 0.8),
            pos2(r.right() - pad, r.bottom() - dock_space),
        );

        let p = ui.painter();
        p.text(
            pos2(area.left() + 4.0, area.top() + 20.0),
            Align2::LEFT_CENTER,
            "Alarms",
            FontId::proportional(26.0),
            Color32::WHITE,
        );

        let add_w = 138.0;
        let add_r = Rect::from_center_size(pos2(area.right() - add_w * 0.5, area.top() + 20.0), vec2(add_w, 38.0));
        tinted_pill(p, add_r, 19.0, SYSTEM_ORANGE, true);
        draw_icon(p, pos2(add_r.left() + 22.0, add_r.center().y), "Plus", Color32::WHITE, 14.0);
        p.text(pos2(add_r.center().x + 10.0, add_r.center().y), Align2::CENTER_CENTER, "New Alarm", FontId::proportional(14.5), Color32::WHITE);
        if ui.interact(add_r, ui.id().with("alarm_add"), egui::Sense::click()).clicked() {
            self.edit = Some((None, Alarm::default(), 0));
            return;
        }

        let list_r = Rect::from_min_max(pos2(area.left(), area.top() + 50.0), area.max);
        if self.cfg.alarms.is_empty() {
            let p = ui.painter();
            glass_card(p, Rect::from_center_size(list_r.center(), vec2(list_r.width().min(360.0), 150.0)), 28.0, Some(SYSTEM_ORANGE), 0.72);
            draw_icon(p, list_r.center() - vec2(0.0, 26.0), "Alarms", alpha(SYSTEM_ORANGE, 0.8), 28.0);
            p.text(list_r.center() + vec2(0.0, 14.0), Align2::CENTER_CENTER, "No alarms set", FontId::proportional(20.0), Color32::WHITE);
            p.text(list_r.center() + vec2(0.0, 40.0), Align2::CENTER_CENTER, "Tap New Alarm to create a wake-up schedule", FontId::proportional(13.0), alpha(Color32::WHITE, 0.55));
            return;
        }

        let mut open = None;
        let mut changed = false;
        let card_w = list_r.width().min(660.0);
        let card_h = 84.0;
        ui.scope_builder(egui::UiBuilder::new().max_rect(list_r), |ui| {
            egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                for (i, a) in self.cfg.alarms.iter_mut().enumerate() {
                    let row_center_pad = ((list_r.width() - card_w) * 0.5).max(0.0);
                    ui.horizontal(|ui| {
                        if row_center_pad > 0.0 {
                            ui.add_space(row_center_pad);
                        }
                        let (card, tap) = ui.allocate_exact_size(vec2(card_w, card_h), egui::Sense::click());
                        let sw = Rect::from_center_size(pos2(card.right() - 44.0, card.center().y), vec2(58.0, 32.0));
                        let flip = ui.interact(sw, tap.id.with("sw"), egui::Sense::click());
                        if flip.clicked() {
                            a.on = !a.on;
                            changed = true;
                        } else if tap.clicked() {
                            open = Some((Some(i), a.clone(), 0));
                        }
                        let x = ui.ctx().animate_bool_responsive(flip.id, a.on);
                        let p = ui.painter();
                        glass_card(p, card, 24.0, if a.on { Some(SYSTEM_ORANGE) } else { None }, if a.on { 0.95 } else { 0.6 });
                        let ink = if a.on { Color32::WHITE } else { alpha(Color32::WHITE, 0.44) };
                        let time_str = if self.cfg.use_12h {
                            let ap = if a.h >= 12 { "PM" } else { "AM" };
                            let h = match a.h % 12 { 0 => 12, v => v };
                            format!("{h}:{:02} {ap}", a.m)
                        } else {
                            format!("{:02}:{:02}", a.h, a.m)
                        };
                        p.text(
                            pos2(card.left() + 24.0, card.center().y - 11.0),
                            Align2::LEFT_CENTER,
                            time_str,
                            FontId::proportional(34.0),
                            ink,
                        );
                        let days: Vec<&str> = a.days.iter().zip(DAYS).filter(|d| *d.0).map(|d| d.1).collect();
                        let day_txt = if days.is_empty() {
                            "Once".to_string()
                        } else if days.len() == 7 {
                            "Every day".to_string()
                        } else {
                            days.join(" ")
                        };
                        let sub = format!(
                            "{}  ·  {}{}",
                            if a.label.is_empty() { "Alarm" } else { &a.label },
                            day_txt,
                            if a.sunrise { "  ·  Sunrise" } else { "" }
                        );
                        p.text(
                            pos2(card.left() + 24.0, card.center().y + 21.0),
                            Align2::LEFT_CENTER,
                            sub,
                            FontId::proportional(13.0),
                            alpha(Color32::WHITE, if a.on { 0.68 } else { 0.35 }),
                        );
                        draw_toggle(p, sw, x, SYSTEM_ORANGE);
                    });
                    ui.add_space(6.0);
                }
            });
        });

        if open.is_some() {
            self.edit = open;
        }
        if changed {
            self.store();
        }
    }

    fn draw_alarm_editor(&mut self, ui: &mut egui::Ui, r: Rect) {
        let Some((index, mut a, mut step)) = self.edit.take() else {
            return;
        };
        let panel_w = (r.width() - 28.0).min(560.0);
        let panel_h = (r.height() - 24.0).min(420.0);
        let panel = Rect::from_center_size(r.center(), vec2(panel_w, panel_h));
        glass_card(ui.painter(), panel, 32.0, Some(SYSTEM_ORANGE), 1.25);

        let inner = panel.shrink2(vec2(22.0, 18.0));
        let mut close = false;
        let mut preview_sound = None;

        // Top nav bar
        let cancel_r = Rect::from_min_size(inner.left_top(), vec2(84.0, 34.0));
        tinted_pill(ui.painter(), cancel_r, 17.0, Color32::WHITE, false);
        ui.painter().text(cancel_r.center(), Align2::CENTER_CENTER, "Cancel", FontId::proportional(14.0), Color32::WHITE);
        if ui.interact(cancel_r, ui.id().with("ed_cancel"), egui::Sense::click()).clicked() {
            close = true;
        }

        let step_titles = ["Set Time", "Repeat & Wake", "Alarm Sound"];
        ui.painter().text(
            pos2(inner.center().x, inner.top() + 17.0),
            Align2::CENTER_CENTER,
            step_titles[step as usize],
            FontId::proportional(17.0),
            Color32::WHITE,
        );

        if index.is_some() {
            let del_r = Rect::from_min_size(pos2(inner.right() - 84.0, inner.top()), vec2(84.0, 34.0));
            tinted_pill(ui.painter(), del_r, 17.0, NIGHT_RED, true);
            ui.painter().text(del_r.center(), Align2::CENTER_CENTER, "Delete", FontId::proportional(14.0), Color32::WHITE);
            if ui.interact(del_r, ui.id().with("ed_del"), egui::Sense::click()).clicked() {
                if let Some(i) = index {
                    self.cfg.alarms.remove(i);
                    self.store();
                }
                close = true;
            }
        }

        let body = Rect::from_min_max(pos2(inner.left(), inner.top() + 48.0), pos2(inner.right(), inner.bottom() - 52.0));
        if step == 0 {
            // Dual Hour / Minute tactile glass wheels
            let wheel_h = (body.height() - 48.0).clamp(130.0, 220.0);
            let lens_r = Rect::from_center_size(pos2(body.center().x, body.top() + wheel_h * 0.5), vec2(260.0, 56.0));
            ui.painter().rect_filled(lens_r, cr(16.0), alpha(Color32::WHITE, 0.10));
            ui.painter().rect_stroke(lens_r, cr(16.0), Stroke::new(1.0, alpha(SYSTEM_ORANGE, 0.45)), StrokeKind::Inside);

            for (idx, (v, n)) in [(&mut a.h, 24u32), (&mut a.m, 60u32)].into_iter().enumerate() {
                let cx = body.center().x + if idx == 0 { -56.0 } else { 56.0 };
                let col_r = Rect::from_center_size(pos2(cx, body.top() + wheel_h * 0.5), vec2(96.0, wheel_h));
                let resp = ui.interact(col_r, ui.id().with(("wheel", idx)), egui::Sense::click_and_drag());
                let id = ui.id().with(("wheel_off", idx));
                let mut off: f32 = ui.data(|d| d.get_temp(id)).unwrap_or(0.0);
                let row_h = wheel_h / 3.0;
                let mut steps = 0i32;
                if resp.dragged() {
                    off += resp.drag_delta().y;
                } else {
                    off *= 0.7;
                }
                while off > row_h * 0.5 {
                    off -= row_h;
                    steps -= 1;
                }
                while off < -row_h * 0.5 {
                    off += row_h;
                    steps += 1;
                }
                if let (true, Some(pos)) = (resp.clicked(), resp.interact_pointer_pos()) {
                    let dir = ((pos.y - col_r.center().y) / row_h).round() as i32;
                    steps += dir;
                    off += dir as f32 * row_h;
                }
                if steps != 0 {
                    *v = (*v as i32 + steps).rem_euclid(n as i32) as u32;
                    if self.fx.is_none() {
                        self.fx = audio::open_fx();
                    }
                    if let Some(out) = &self.fx {
                        audio::tick(out);
                    }
                }
                if !resp.dragged() && off.abs() < 0.5 {
                    off = 0.0;
                }
                if off != 0.0 {
                    ui.ctx().request_repaint();
                }
                ui.data_mut(|d| d.insert_temp(id, off));
                let painter = ui.painter().with_clip_rect(col_r);
                for k in -2i32..=2 {
                    let val = (*v as i32 + k).rem_euclid(n as i32);
                    let y = col_r.center().y + k as f32 * row_h + off;
                    let near = 1.0 - ((y - col_r.center().y).abs() / row_h).min(1.0);
                    painter.text(pos2(cx, y), Align2::CENTER_CENTER, format!("{val:02}"), FontId::proportional(24.0 + 22.0 * near), alpha(Color32::WHITE, 0.28 + 0.72 * near));
                }
            }
            ui.painter().text(pos2(body.center().x, body.top() + wheel_h * 0.5), Align2::CENTER_CENTER, ":", FontId::proportional(40.0), SYSTEM_ORANGE);

            // Quick label pills
            let ly = body.bottom() - 22.0;
            let gap = 8.0;
            let lw = (body.width() - gap * (LABELS.len() as f32 - 1.0)) / LABELS.len() as f32;
            for (i, lbl) in LABELS.iter().enumerate() {
                let lr = Rect::from_min_size(pos2(body.left() + i as f32 * (lw + gap), ly - 15.0), vec2(lw, 30.0));
                let on = a.label == *lbl;
                tinted_pill(ui.painter(), lr, 15.0, SYSTEM_ORANGE, on);
                ui.painter().text(lr.center(), Align2::CENTER_CENTER, *lbl, FontId::proportional(12.5), Color32::WHITE);
                if ui.interact(lr, ui.id().with(("lbl", lbl)), egui::Sense::click()).clicked() {
                    a.label = (*lbl).into();
                }
            }
        } else if step == 1 {
            // Day circles + Quick presets + Sunrise Wake toggle
            let ds = ((body.width() - 48.0) / 7.0).clamp(36.0, 56.0);
            let total_w = ds * 7.0 + 48.0;
            let dy = body.top() + 36.0;
            for (i, (on, name)) in a.days.iter_mut().zip(DAYS).enumerate() {
                let dr = Rect::from_center_size(
                    pos2(body.center().x - total_w * 0.5 + ds * 0.5 + i as f32 * (ds + 8.0), dy),
                    vec2(ds, ds),
                );
                tinted_pill(ui.painter(), dr, ds * 0.5, SYSTEM_ORANGE, *on);
                ui.painter().text(dr.center(), Align2::CENTER_CENTER, name, FontId::proportional(15.0), Color32::WHITE);
                if ui.interact(dr, ui.id().with(("day", i)), egui::Sense::click()).clicked() {
                    *on = !*on;
                }
            }
            // Presets
            let presets = [
                ("Once", [false; 7]),
                ("Weekdays", [true, true, true, true, true, false, false]),
                ("Weekends", [false, false, false, false, false, true, true]),
                ("Daily", [true; 7]),
            ];
            let pw = (body.width() - 24.0) / 4.0;
            let py = dy + ds * 0.5 + 32.0;
            for (i, (lbl, mask)) in presets.into_iter().enumerate() {
                let pr = Rect::from_min_size(pos2(body.left() + i as f32 * (pw + 8.0), py), vec2(pw, 32.0));
                tinted_pill(ui.painter(), pr, 16.0, SYSTEM_ORANGE, a.days == mask);
                ui.painter().text(pr.center(), Align2::CENTER_CENTER, lbl, FontId::proportional(13.0), Color32::WHITE);
                if ui.interact(pr, ui.id().with(("pre", lbl)), egui::Sense::click()).clicked() {
                    a.days = mask;
                }
            }
            // Sunrise pre-wake toggle row
            let sr_r = Rect::from_min_size(pos2(body.left(), py + 52.0), vec2(body.width(), 54.0));
            glass_card(ui.painter(), sr_r, 18.0, Some(SYSTEM_GOLD), 0.75);
            ui.painter().text(pos2(sr_r.left() + 18.0, sr_r.center().y - 9.0), Align2::LEFT_CENTER, "Sunrise Wake Glow", FontId::proportional(15.0), Color32::WHITE);
            ui.painter().text(pos2(sr_r.left() + 18.0, sr_r.center().y + 10.0), Align2::LEFT_CENTER, "Gradually brightens amber glow 10 min before ringing", FontId::proportional(12.0), alpha(Color32::WHITE, 0.58));
            let sw = Rect::from_center_size(pos2(sr_r.right() - 40.0, sr_r.center().y), vec2(52.0, 28.0));
            let sw_resp = ui.interact(sw, ui.id().with("sr_sw"), egui::Sense::click());
            if sw_resp.clicked() {
                a.sunrise = !a.sunrise;
            }
            let ax = ui.ctx().animate_bool_responsive(sw_resp.id, a.sunrise);
            draw_toggle(ui.painter(), sw, ax, SYSTEM_GOLD);
        } else {
            // Sound picker
            let sounds = list_sounds(&self.dir);
            ui.scope_builder(egui::UiBuilder::new().max_rect(body), |ui| {
                egui::ScrollArea::vertical().show(ui, |ui| {
                    for s in sounds {
                        let (sr, resp) = ui.allocate_exact_size(vec2(body.width() - 8.0, 42.0), egui::Sense::click());
                        let sel = a.sound == s;
                        tinted_pill(ui.painter(), sr, 14.0, SYSTEM_ORANGE, sel);
                        ui.painter().text(pos2(sr.left() + 18.0, sr.center().y), Align2::LEFT_CENTER, &s, FontId::proportional(15.0), Color32::WHITE);
                        if sel {
                            ui.painter().text(pos2(sr.right() - 18.0, sr.center().y), Align2::RIGHT_CENTER, "Selected", FontId::proportional(12.5), Color32::WHITE);
                        }
                        if resp.clicked() {
                            a.sound = s.clone();
                            preview_sound = Some(s);
                        }
                        ui.add_space(4.0);
                    }
                });
            });
        }

        // Bottom Next / Save button
        let next_r = Rect::from_center_size(pos2(inner.center().x, inner.bottom() - 20.0), vec2((inner.width() * 0.56).max(160.0), 42.0));
        tinted_pill(ui.painter(), next_r, 21.0, SYSTEM_ORANGE, true);
        ui.painter().text(
            next_r.center(),
            Align2::CENTER_CENTER,
            if step == 2 { "Save Alarm" } else { "Continue" },
            FontId::proportional(16.0),
            Color32::WHITE,
        );
        if ui.interact(next_r, ui.id().with("ed_next"), egui::Sense::click()).clicked() {
            if step < 2 {
                step += 1;
            } else {
                a.on = true;
                match index {
                    Some(i) => self.cfg.alarms[i] = a.clone(),
                    None => self.cfg.alarms.push(a.clone()),
                }
                self.store();
                close = true;
            }
        }

        if let Some(s) = preview_sound {
            self.play(&s);
        }
        if close {
            self.audio = None;
        } else {
            self.edit = Some((index, a, step));
        }
    }

    /// Face Studio (long-press clock or from Settings) with live preview & accent swatches.
    fn draw_faces(&mut self, ui: &mut egui::Ui, r: Rect) {
        let preview_h = r.height() * 0.62;
        let preview_r = Rect::from_min_size(r.left_top() + vec2(12.0, 8.0), vec2(r.width() - 24.0, preview_h));
        glass_card(ui.painter(), preview_r, 30.0, Some(self.accent()), 0.55);
        let fc = self.face_ctx(true);
        draw_face(ui, preview_r.shrink(14.0), self.preview, &fc);

        // Prev / Next chevron pills
        for (dir, label, x) in [(-1isize, "<", preview_r.left() + 26.0), (1, ">", preview_r.right() - 26.0)] {
            let br = Rect::from_center_size(pos2(x, preview_r.center().y), vec2(40.0, 40.0));
            glass_card(ui.painter(), br, 20.0, None, 1.0);
            ui.painter().text(br.center(), Align2::CENTER_CENTER, label, FontId::proportional(20.0), Color32::WHITE);
            if ui.interact(br, ui.id().with(("fnav", dir)), egui::Sense::click()).clicked() {
                let n = FACE_NAMES.len() as isize;
                self.preview = ((self.preview as isize + dir + n) % n) as usize;
            }
        }

        // Control deck beneath preview
        let deck_y = preview_r.bottom() + 12.0;
        let p = ui.painter();
        p.text(
            pos2(r.center().x, deck_y + 12.0),
            Align2::CENTER_CENTER,
            FACE_NAMES[self.preview % FACE_NAMES.len()],
            FontId::proportional(22.0),
            Color32::WHITE,
        );
        p.text(
            pos2(r.center().x, deck_y + 34.0),
            Align2::CENTER_CENTER,
            FACE_DESCS[self.preview % FACE_DESCS.len()],
            FontId::proportional(13.0),
            alpha(Color32::WHITE, 0.60),
        );

        // Accent color swatches
        let sw_y = deck_y + 66.0;
        let sw_gap = 12.0;
        let sw_sz = 34.0;
        let total_sw = ACCENTS.len() as f32 * sw_sz + (ACCENTS.len() - 1) as f32 * sw_gap;
        for (i, col) in ACCENTS.iter().enumerate() {
            let sx = r.center().x - total_sw * 0.5 + sw_sz * 0.5 + i as f32 * (sw_sz + sw_gap);
            let sr = Rect::from_center_size(pos2(sx, sw_y), vec2(sw_sz, sw_sz));
            ui.painter().circle_filled(sr.center(), sw_sz * 0.42, *col);
            if self.cfg.color == i {
                ui.painter().circle_stroke(sr.center(), sw_sz * 0.50, Stroke::new(2.2, Color32::WHITE));
            }
            if ui.interact(sr, ui.id().with(("swatch", i)), egui::Sense::click()).clicked() {
                self.cfg.color = i;
                self.store();
            }
        }

        // Use button + cancel
        let btn_y = (sw_y + 44.0).min(r.bottom() - 30.0);
        let use_r = Rect::from_center_size(pos2(r.center().x, btn_y), vec2(190.0, 40.0));
        tinted_pill(ui.painter(), use_r, 20.0, self.accent(), true);
        let use_ink = if self.cfg.color == 0 {
            Color32::from_rgb(16, 20, 28)
        } else {
            Color32::WHITE
        };
        ui.painter().text(use_r.center(), Align2::CENTER_CENTER, "Use This Face", FontId::proportional(15.5), use_ink);
        if ui.interact(use_r, ui.id().with("face_use"), egui::Sense::click()).clicked() {
            self.cfg.face = self.preview;
            self.store();
            self.goto(Page::Clock, vec2(0.0, -0.15));
        }
    }

    /// Precision circular Timer screen with Pause/Resume & preset chips.
    fn draw_timer(&mut self, ui: &mut egui::Ui, r: Rect) {
        let pad = (r.width().min(r.height()) * 0.032).clamp(12.0, 22.0);
        let dock_space = (r.height() * 0.115).clamp(52.0, 68.0);
        let area = Rect::from_min_max(pos2(r.left() + pad, r.top() + pad), pos2(r.right() - pad, r.bottom() - dock_space));
        let landscape = area.width() > area.height() * 1.15;

        let ring_rad = if landscape {
            (area.height() * 0.40).clamp(66.0, 125.0)
        } else {
            (area.width() * 0.30).clamp(72.0, 130.0)
        };
        let ring_c = if landscape {
            pos2(area.left() + ring_rad + 44.0, area.center().y)
        } else {
            pos2(area.center().x, area.top() + ring_rad + 16.0)
        };

        let rem = self.timer_remaining();
        let secs = rem.as_secs();
        let frac = self.timer_fraction();
        let p = ui.painter();
        p.circle_filled(ring_c, ring_rad, alpha(Color32::from_rgb(16, 20, 30), 0.52));
        p.circle_stroke(ring_c, ring_rad, Stroke::new(8.0, alpha(Color32::WHITE, 0.12)));
        draw_arc(p, ring_c, ring_rad, 0.0, frac, Stroke::new(8.0, SYSTEM_PINK), 64);

        let digits = format!("{:02}:{:02}", secs / 60, secs % 60);
        p.text(ring_c - vec2(0.0, 6.0), Align2::CENTER_CENTER, digits, FontId::proportional((ring_rad * 0.46).clamp(32.0, 56.0)), Color32::WHITE);
        let state_lbl = match self.timer_state {
            TimerState::Idle => "READY",
            TimerState::Running { .. } => "RUNNING",
            TimerState::Paused { .. } => "PAUSED",
        };
        p.text(ring_c + vec2(0.0, ring_rad * 0.38), Align2::CENTER_CENTER, state_lbl, FontId::proportional(12.0), SYSTEM_PINK);

        // Controls area
        let ctrl_r = if landscape {
            Rect::from_min_max(pos2(ring_c.x + ring_rad + 36.0, area.top() + 20.0), pos2(area.right() - 12.0, area.bottom() - 20.0))
        } else {
            Rect::from_min_max(pos2(area.left() + 8.0, ring_c.y + ring_rad + 22.0), area.max)
        };

        let is_idle = matches!(self.timer_state, TimerState::Idle);
        let is_running = matches!(self.timer_state, TimerState::Running { .. });

        if is_idle {
            let presets = [1u64, 3, 5, 10, 15, 25];
            let cols = 3;
            let gap = 10.0;
            let pw = (ctrl_r.width() - gap * (cols as f32 - 1.0)) / cols as f32;
            let ph = 42.0;
            for (i, m) in presets.into_iter().enumerate() {
                let pr = Rect::from_min_size(
                    pos2(ctrl_r.left() + (i % cols) as f32 * (pw + gap), ctrl_r.top() + (i / cols) as f32 * (ph + gap)),
                    vec2(pw, ph),
                );
                tinted_pill(ui.painter(), pr, 21.0, SYSTEM_PINK, self.timer_min == m);
                ui.painter().text(pr.center(), Align2::CENTER_CENTER, format!("{m}m"), FontId::proportional(15.0), Color32::WHITE);
                if ui.interact(pr, ui.id().with(("tp", m)), egui::Sense::click()).clicked() {
                    self.timer_min = m;
                }
            }
            let fine_y = ctrl_r.top() + ph * 2.0 + gap * 2.0 + 12.0;
            let fw = (ctrl_r.width() - gap * 2.0) / 3.0;
            for (i, (lbl, delta)) in [("-1m", -1i64), ("+1m", 1), ("+5m", 5)].into_iter().enumerate() {
                let fr = Rect::from_min_size(pos2(ctrl_r.left() + i as f32 * (fw + gap), fine_y), vec2(fw, 36.0));
                tinted_pill(ui.painter(), fr, 18.0, Color32::WHITE, false);
                ui.painter().text(fr.center(), Align2::CENTER_CENTER, lbl, FontId::proportional(14.0), Color32::WHITE);
                if ui.interact(fr, ui.id().with(("tf", lbl)), egui::Sense::click()).clicked() {
                    self.timer_min = (self.timer_min as i64 + delta).clamp(1, 180) as u64;
                }
            }
            let start_r = Rect::from_min_size(pos2(ctrl_r.left(), fine_y + 52.0), vec2(ctrl_r.width(), 46.0));
            tinted_pill(ui.painter(), start_r, 23.0, SYSTEM_PINK, true);
            ui.painter().text(start_r.center(), Align2::CENTER_CENTER, "Start Timer", FontId::proportional(17.0), Color32::WHITE);
            if ui.interact(start_r, ui.id().with("t_start"), egui::Sense::click()).clicked() {
                let dur = Duration::from_secs(self.timer_min * 60);
                self.timer_state = TimerState::Running { end: Instant::now() + dur, total: dur };
            }
        } else {
            let cy = ctrl_r.center().y;
            let bw = (ctrl_r.width() - 12.0) * 0.5;
            let pause_r = Rect::from_center_size(pos2(ctrl_r.left() + bw * 0.5, cy), vec2(bw, 52.0));
            let reset_r = Rect::from_center_size(pos2(ctrl_r.right() - bw * 0.5, cy), vec2(bw, 52.0));
            tinted_pill(ui.painter(), pause_r, 26.0, SYSTEM_ORANGE, true);
            ui.painter().text(
                pause_r.center(),
                Align2::CENTER_CENTER,
                if is_running { "Pause" } else { "Resume" },
                FontId::proportional(17.0),
                Color32::WHITE,
            );
            if ui.interact(pause_r, ui.id().with("t_pr"), egui::Sense::click()).clicked() {
                self.timer_state = match self.timer_state {
                    TimerState::Running { end, total } => TimerState::Paused {
                        left: end.saturating_duration_since(Instant::now()),
                        total,
                    },
                    TimerState::Paused { left, total } => TimerState::Running {
                        end: Instant::now() + left,
                        total,
                    },
                    TimerState::Idle => TimerState::Idle,
                };
            }
            tinted_pill(ui.painter(), reset_r, 26.0, NIGHT_RED, true);
            ui.painter().text(reset_r.center(), Align2::CENTER_CENTER, "Reset", FontId::proportional(17.0), Color32::WHITE);
            if ui.interact(reset_r, ui.id().with("t_rst"), egui::Sense::click()).clicked() {
                self.timer_state = TimerState::Idle;
            }
        }
    }

    /// Warm Bedside Night Light / StandBy ambient lamp (tap top pills to switch warmth).
    fn draw_night_lamp(&mut self, ui: &mut egui::Ui, screen: Rect) {
        let now = Local::now();
        let modes = [
            ("Candle", Color32::from_rgb(255, 138, 52)),
            ("Amber", Color32::from_rgb(255, 174, 88)),
            ("Soft Gold", Color32::from_rgb(255, 214, 146)),
            ("Night Red", Color32::from_rgb(168, 30, 22)),
        ];
        let (lbl, col) = modes[self.cfg.lamp_mode % modes.len()];
        let p = ui.painter();
        p.rect_filled(screen, cr(0.0), col);
        let text_col = if self.cfg.lamp_mode % modes.len() == 3 {
            Color32::from_rgba_unmultiplied(255, 190, 180, 210)
        } else {
            Color32::from_rgba_unmultiplied(60, 32, 10, 150)
        };
        p.text(
            screen.center() - vec2(0.0, 10.0),
            Align2::CENTER_CENTER,
            self.format_clock(now.hour(), now.minute()),
            FontId::proportional((screen.height() * 0.22).clamp(48.0, 110.0)),
            text_col,
        );
        p.text(
            screen.center() + vec2(0.0, screen.height() * 0.14),
            Align2::CENTER_CENTER,
            format!("{lbl}  ·  Tap anywhere to close"),
            FontId::proportional(14.0),
            text_col,
        );

        // Register background exit first so warmth pills win hit-testing
        let exit_clicked = ui.interact(screen, ui.id().with("lamp_exit"), egui::Sense::click()).clicked();

        // Warmth switcher pills at bottom
        let pw = 88.0;
        let gap = 10.0;
        let tw = modes.len() as f32 * pw + (modes.len() - 1) as f32 * gap;
        let mut pill_clicked = false;
        for (i, (mname, mcol)) in modes.into_iter().enumerate() {
            let mr = Rect::from_center_size(
                pos2(screen.center().x - tw * 0.5 + pw * 0.5 + i as f32 * (pw + gap), screen.bottom() - 34.0),
                vec2(pw, 34.0),
            );
            let sel = self.cfg.lamp_mode % modes.len() == i;
            p.rect_filled(mr, cr(17.0), Color32::from_black_alpha(if sel { 125 } else { 70 }));
            if sel {
                p.rect_stroke(mr, cr(17.0), Stroke::new(1.5, Color32::WHITE), StrokeKind::Inside);
            }
            p.circle_filled(pos2(mr.left() + 14.0, mr.center().y), 5.0, mcol);
            p.text(pos2(mr.center().x + 6.0, mr.center().y), Align2::CENTER_CENTER, mname, FontId::proportional(12.0), Color32::WHITE);
            if ui.interact(mr, ui.id().with(("lamp", i)), egui::Sense::click()).clicked() {
                self.cfg.lamp_mode = i;
                self.store();
                pill_clicked = true;
            }
        }

        if exit_clicked && !pill_clicked {
            self.goto(Page::Clock, vec2(0.0, -0.1));
        }
    }

    /// Full scrollable OS Settings hub.
    fn draw_menu(&mut self, ui: &mut egui::Ui, r: Rect) {
        let pad = (r.width().min(r.height()) * 0.032).clamp(12.0, 22.0);
        let dock_space = (r.height() * 0.115).clamp(52.0, 68.0);
        let area = Rect::from_min_max(pos2(r.left() + pad, r.top() + pad), pos2(r.right() - pad, r.bottom() - dock_space));

        ui.painter().text(
            pos2(area.left() + 4.0, area.top() + 20.0),
            Align2::LEFT_CENTER,
            "Settings",
            FontId::proportional(26.0),
            Color32::WHITE,
        );

        let list_r = Rect::from_min_max(pos2(area.left(), area.top() + 48.0), area.max);
        let row_w = list_r.width().min(640.0);
        let offset_x = ((list_r.width() - row_w) * 0.5).max(0.0);

        ui.scope_builder(egui::UiBuilder::new().max_rect(list_r), |ui| {
            egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                let toggle_row = |ui: &mut egui::Ui, id: &str, title: &str, sub: &str, val: &mut bool, col: Color32| -> bool {
                    let mut changed = false;
                    ui.horizontal(|ui| {
                        if offset_x > 0.0 {
                            ui.add_space(offset_x);
                        }
                        let (row, resp) = ui.allocate_exact_size(vec2(row_w, 60.0), egui::Sense::click());
                        if resp.clicked() {
                            *val = !*val;
                            changed = true;
                        }
                        let p = ui.painter();
                        glass_card(p, row, 20.0, None, 0.85);
                        p.text(pos2(row.left() + 20.0, row.center().y - 9.0), Align2::LEFT_CENTER, title, FontId::proportional(15.5), Color32::WHITE);
                        p.text(pos2(row.left() + 20.0, row.center().y + 11.0), Align2::LEFT_CENTER, sub, FontId::proportional(12.0), alpha(Color32::WHITE, 0.55));
                        let sw = Rect::from_center_size(pos2(row.right() - 42.0, row.center().y), vec2(52.0, 28.0));
                        let ax = ui.ctx().animate_bool_responsive(ui.id().with(id), *val);
                        draw_toggle(p, sw, ax, col);
                    });
                    ui.add_space(6.0);
                    changed
                };

                ui.horizontal(|ui| {
                    ui.add_space(offset_x);
                    if ui.add_sized(vec2(row_w, 56.0), egui::Button::new(egui::RichText::new("All apps  >").size(17.0))).clicked() {
                        self.open_apps();
                        self.goto(Page::Apps, vec2(0.0, 0.2));
                    }
                });
                // Clock Face Studio link row
                ui.horizontal(|ui| {
                    if offset_x > 0.0 {
                        ui.add_space(offset_x);
                    }
                    let (row, resp) = ui.allocate_exact_size(vec2(row_w, 64.0), egui::Sense::click());
                    glass_card(ui.painter(), row, 20.0, Some(self.accent()), 0.92);
                    draw_icon(ui.painter(), pos2(row.left() + 30.0, row.center().y), "Faces", self.accent(), 20.0);
                    ui.painter().text(pos2(row.left() + 56.0, row.center().y - 9.0), Align2::LEFT_CENTER, "Clock Face & Color Studio", FontId::proportional(16.0), Color32::WHITE);
                    ui.painter().text(
                        pos2(row.left() + 56.0, row.center().y + 11.0),
                        Align2::LEFT_CENTER,
                        format!("{}  ·  {}", FACE_NAMES[self.cfg.face % FACE_NAMES.len()], ACCENT_NAMES[self.cfg.color % ACCENT_NAMES.len()]),
                        FontId::proportional(12.5),
                        alpha(Color32::WHITE, 0.65),
                    );
                    ui.painter().text(pos2(row.right() - 22.0, row.center().y), Align2::RIGHT_CENTER, ">", FontId::proportional(18.0), alpha(Color32::WHITE, 0.55));
                    if resp.clicked() {
                        self.preview = self.cfg.face % FACE_NAMES.len();
                        self.goto(Page::Faces, vec2(0.0, 0.2));
                    }
                });
                ui.add_space(6.0);

                if toggle_row(ui, "s_12h", "12-Hour Clock", "Show AM / PM instead of 24-hour time", &mut self.cfg.use_12h, SYSTEM_BLUE) {
                    self.store();
                }
                if toggle_row(ui, "s_sec", "Show Seconds", "Live seconds sweep bar or tick ring", &mut self.cfg.show_seconds, SYSTEM_TEAL) {
                    self.store();
                }
                if toggle_row(ui, "s_f", "Fahrenheit (°F)", "Use °F instead of °C across weather cards", &mut self.cfg.fahrenheit, SYSTEM_ORANGE) {
                    self.store();
                }
                if toggle_row(ui, "s_an", "Auto Night Mood", "Shift ambient glow darker between 22:00 and 07:00", &mut self.cfg.auto_night, SYSTEM_PURPLE) {
                    self.store();
                }

                // Snooze duration slider card
                ui.horizontal(|ui| {
                    if offset_x > 0.0 {
                        ui.add_space(offset_x);
                    }
                    let (row, _) = ui.allocate_exact_size(vec2(row_w, 72.0), egui::Sense::hover());
                    glass_card(ui.painter(), row, 20.0, None, 0.85);
                    let mins = self.snooze_minutes();
                    ui.painter().text(pos2(row.left() + 20.0, row.top() + 20.0), Align2::LEFT_CENTER, format!("Snooze Duration: {mins} min"), FontId::proportional(15.0), Color32::WHITE);
                    let mut sf = mins as f32 / 30.0;
                    let sr = Rect::from_min_max(pos2(row.left() + 20.0, row.top() + 36.0), pos2(row.right() - 20.0, row.bottom() - 10.0));
                    if self.capsule_slider(ui, "s_snooze", sr, &mut sf, "Alarms", SYSTEM_ORANGE) {
                        self.cfg.snooze = (sf * 30.0).round().clamp(1.0, 30.0) as u64;
                        self.store();
                    }
                });
                ui.add_space(6.0);

                // Gesture hint card
                ui.horizontal(|ui| {
                    if offset_x > 0.0 {
                        ui.add_space(offset_x);
                    }
                    let (row, _) = ui.allocate_exact_size(vec2(row_w, 74.0), egui::Sense::hover());
                    glass_card(ui.painter(), row, 20.0, None, 0.65);
                    ui.painter().text(pos2(row.left() + 20.0, row.top() + 20.0), Align2::LEFT_CENTER, "Gestures", FontId::proportional(14.5), self.accent());
                    ui.painter().text(
                        pos2(row.left() + 20.0, row.top() + 44.0),
                        Align2::LEFT_CENTER,
                        "Swipe Right: HomeView  ·  Left: Alarms / Weather  ·  Down: Controls  ·  Up: Display  ·  Hold: Faces",
                        FontId::proportional(12.0),
                        alpha(Color32::WHITE, 0.65),
                    );
                });
            });
        });
    }

    fn draw_ringing(&mut self, ui: &mut egui::Ui, r: Rect, a: Alarm) {
        let now = Local::now();
        let unit = r.width().min(r.height());
        let pulse = (ui.ctx().input(|i| i.time) as f32 * 2.5).sin() * 0.5 + 0.5;
        let p = ui.painter();

        p.text(
            pos2(r.center().x, r.top() + r.height() * 0.22),
            Align2::CENTER_CENTER,
            if a.label.is_empty() { "ALARM" } else { &a.label }.to_uppercase(),
            FontId::proportional((unit * 0.055).clamp(15.0, 22.0)),
            alpha(SYSTEM_GOLD, 0.85 + 0.15 * pulse),
        );
        p.text(
            pos2(r.center().x, r.center().y - unit * 0.06),
            Align2::CENTER_CENTER,
            self.format_clock(now.hour(), now.minute()),
            FontId::proportional((unit * 0.34).clamp(52.0, 128.0)),
            Color32::WHITE,
        );

        let btn_w = (r.width() * 0.34).clamp(140.0, 220.0);
        let btn_h = 58.0;
        let gap = 20.0;
        let by = r.bottom() - r.height() * 0.20;
        let snooze_r = Rect::from_center_size(pos2(r.center().x - btn_w * 0.5 - gap * 0.5, by), vec2(btn_w, btn_h));
        let stop_r = Rect::from_center_size(pos2(r.center().x + btn_w * 0.5 + gap * 0.5, by), vec2(btn_w, btn_h));

        glass_card(p, snooze_r, 29.0, Some(Color32::WHITE), 1.2);
        p.text(snooze_r.center(), Align2::CENTER_CENTER, format!("Snooze {}m", self.snooze_minutes()), FontId::proportional(19.0), Color32::WHITE);
        tinted_pill(p, stop_r, 29.0, SYSTEM_ORANGE, true);
        p.text(stop_r.center(), Align2::CENTER_CENTER, "Stop", FontId::proportional(20.0), Color32::WHITE);

        let snoozed = ui.interact(snooze_r, ui.id().with("ring_sn"), egui::Sense::click()).clicked();
        let stopped = ui.interact(stop_r, ui.id().with("ring_st"), egui::Sense::click()).clicked();
        if snoozed || stopped {
            if snoozed {
                self.snooze = Some((Instant::now() + Duration::from_secs(self.snooze_minutes() * 60), a));
            }
            self.ringing = None;
            self.audio = None;
        }
        ui.ctx().request_repaint();
    }

    fn draw(&mut self, ctx: &egui::Context) {
        self.tick();
        self.gestures(ctx);
        ctx.request_repaint_after(Duration::from_millis(500));

        let mut look = egui::Visuals::dark();
        for w in [
            &mut look.widgets.inactive,
            &mut look.widgets.hovered,
            &mut look.widgets.active,
            &mut look.widgets.open,
        ] {
            w.corner_radius = cr(20.0);
        }
        ctx.set_visuals(look);
        ctx.style_mut(|st| {
            st.animation_time = 0.24;
            st.spacing.item_spacing = vec2(10.0, 10.0);
        });

        let frame = egui::Frame::new().fill(Color32::BLACK).inner_margin(0);
        egui::CentralPanel::default().frame(frame).show(ctx, |ui| {
            let screen = ui.max_rect();

            if self.page == Page::Night && self.ringing.is_none() {
                self.draw_night_lamp(ui, screen);
                return;
            }

            // Flat black background; only the sunrise alarm adds a warm glow
            let glow = if self.ringing.is_some() {
                0.85
            } else {
                self.next_alarm_info().2.map_or(0.0, |m| ((10.0 - m as f32) / 10.0).clamp(0.0, 0.85))
            };
            ui.painter().rect_filled(screen, cr(0.0), theme::mix_color(Color32::BLACK, Color32::from_rgb(150, 72, 18), glow));
            // Keep controls clear of Android's navigation bar
            let mut screen = screen;
            if cfg!(target_os = "android") {
                screen.max.y -= 48.0;
            }

            if let Some(a) = self.ringing.clone() {
                self.draw_ringing(ui, screen, a);
                return;
            }

            // Smooth ease-out swipe transition
            let t = (self.anim.1.elapsed().as_secs_f32() / 0.36).min(1.0);
            let left = (1.0 - t).powi(4);
            if t < 1.0 {
                ctx.request_repaint();
            }

            if matches!(self.page, Page::Quick | Page::Settings) {
                let top = self.page == Page::Quick;
                self.draw_sheet(ui, screen, left, top);
                return;
            }

            // Live horizontal rubberband follow while dragging
            let held = match (self.press, ctx.input(|i| i.pointer.interact_pos())) {
                (Some(a), Some(b))
                    if self.edit.is_none()
                        && matches!(self.page, Page::Home | Page::Clock | Page::Alarms | Page::Weather)
                        && (b.x - a.x).abs() > (b.y - a.y).abs() =>
                {
                    (b.x - a.x) * 0.42
                }
                _ => 0.0,
            };
            if self.press.is_some() {
                ctx.request_repaint();
            }

            let slide_offset = self.anim.0 * screen.size() * left + vec2(held, 0.0);
            let mut content_r = screen.translate(slide_offset);
            if !matches!(self.page, Page::Clock | Page::Faces) {
                content_r.max.y -= 44.0;
            }

            // The incoming page fades in as it slides
            ui.multiply_opacity(1.0 - (left * self.anim.0.length() * 3.0).min(1.0) * 0.6);

            // Redraw faster only while something is visibly moving
            let sweeping = self.page == Page::Clock && self.effective_face() == 3;
            let counting = self.page == Page::Timer && matches!(self.timer_state, TimerState::Running { .. });
            if sweeping || counting {
                ctx.request_repaint_after(Duration::from_millis(33));
            }

            match self.page {
                Page::Clock => {
                    let bg = ui.interact(screen, ui.id().with("clock_bg"), egui::Sense::click_and_drag());
                    let fc = self.face_ctx(false);
                    draw_face(ui, content_r.shrink(20.0), self.effective_face(), &fc);
                    self.draw_page_dots(ui, screen, 1);
                    if bg.long_touched() {
                        self.preview = self.cfg.face % FACE_NAMES.len();
                        self.goto(Page::Faces, vec2(0.0, 0.15));
                        self.press = None;
                    }
                }
                Page::Home => {
                    ui.scope_builder(egui::UiBuilder::new().max_rect(content_r), |ui| {
                        self.draw_home(ui, content_r);
                    });
                    self.draw_dock(ui, screen);
                }
                Page::Alarms => {
                    ui.scope_builder(egui::UiBuilder::new().max_rect(content_r), |ui| {
                        self.draw_alarms(ui, content_r);
                    });
                    if self.edit.is_none() {
                        self.draw_dock(ui, screen);
                    }
                }
                Page::Weather => {
                    ui.scope_builder(egui::UiBuilder::new().max_rect(content_r), |ui| {
                        self.draw_weather(ui, content_r);
                    });
                    self.draw_dock(ui, screen);
                }
                Page::Faces => {
                    ui.scope_builder(egui::UiBuilder::new().max_rect(content_r), |ui| {
                        self.draw_faces(ui, content_r);
                    });
                }
                Page::Timer => {
                    ui.scope_builder(egui::UiBuilder::new().max_rect(content_r), |ui| {
                        self.draw_timer(ui, content_r);
                    });
                    self.draw_dock(ui, screen);
                }
                Page::Menu => {
                    ui.scope_builder(egui::UiBuilder::new().max_rect(content_r), |ui| {
                        self.draw_menu(ui, content_r);
                    });
                    self.draw_dock(ui, screen);
                }
                Page::Apps => {
                    ui.scope_builder(egui::UiBuilder::new().max_rect(content_r), |ui| {
                        self.draw_apps(ui, content_r);
                    });
                    self.draw_dock(ui, screen);
                }
                Page::Quick | Page::Settings | Page::Night => {}
            }
        });

        // Adaptive software dim overlay (bypassed when ringing or night lamp)
        if self.ringing.is_none() && self.page != Page::Night && self.cfg.dim > 0.01 {
            ctx.layer_painter(egui::LayerId::new(egui::Order::Foreground, "dim".into()))
                .rect_filled(
                    ctx.screen_rect(),
                    cr(0.0),
                    Color32::from_black_alpha((self.cfg.dim * 230.0) as u8),
                );
        }
    }
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _: &mut eframe::Frame) {
        self.draw(ctx);
    }
}

#[cfg(target_os = "android")]
#[no_mangle]
fn android_main(app: android_activity::AndroidApp) {
    use android_activity::WindowManagerFlags as F;
    app.set_window_flags(F::KEEP_SCREEN_ON | F::FULLSCREEN, F::empty());
    let _ = apps::HANDLES.set((app.vm_as_ptr() as usize, app.activity_as_ptr() as usize));
    let dir = app
        .external_data_path()
        .or_else(|| app.internal_data_path())
        .unwrap_or_default();
    let _ = fs::create_dir_all(&dir);
    let opts = eframe::NativeOptions {
        android_app: Some(app),
        ..Default::default()
    };
    let _ = eframe::run_native(
        "BedClock",
        opts,
        Box::new(|_| Ok(Box::new(App::new(dir)))),
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    fn swipe(app: &mut App, ctx: &egui::Context, x: f32, y: f32) {
        let start = pos2(400.0, 240.0);
        for (pos, pressed) in [(start, true), (start + vec2(x, y), false)] {
            let events = vec![
                egui::Event::PointerMoved(pos),
                egui::Event::PointerButton {
                    pos,
                    pressed,
                    button: egui::PointerButton::Primary,
                    modifiers: Default::default(),
                },
            ];
            let screen_rect = Some(Rect::from_min_size(egui::Pos2::ZERO, vec2(800.0, 480.0)));
            let _ = ctx.run(
                egui::RawInput {
                    events,
                    screen_rect,
                    ..Default::default()
                },
                |c| app.draw(c),
            );
        }
    }

    #[test]
    fn swipes_move_between_pages() {
        let (mut a, c) = (
            App::new(std::env::temp_dir().join("nc-homeview-test")),
            egui::Context::default(),
        );
        for (x, y, want) in [
            (200.0, 0.0, Page::Home),
            (-200.0, 0.0, Page::Clock),
            (-200.0, 0.0, Page::Alarms),
            (-200.0, 0.0, Page::Weather),
            (200.0, 0.0, Page::Alarms),
            (200.0, 0.0, Page::Clock),
            (0.0, 150.0, Page::Quick),
            (0.0, -150.0, Page::Clock),
            (0.0, -150.0, Page::Settings),
            (0.0, 150.0, Page::Clock),
        ] {
            swipe(&mut a, &c, x, y);
            assert!(a.page == want, "swipe {x} {y}: got {:?}, want {:?}", a.page, want);
        }
    }
}
