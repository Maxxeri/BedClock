use crate::theme::{
    alpha, cr, draw_arc, draw_icon, draw_weather_art, glass_card, mix_color, NIGHT_RED,
    NIGHT_RED_DIM, SYSTEM_BLUE, SYSTEM_GOLD, SYSTEM_ORANGE,
};
use crate::weather::WeatherData;
use chrono::{Local, Timelike};
use eframe::egui::{self, pos2, vec2, Align2, Color32, FontId, Painter, Rect, Stroke, StrokeKind};

pub const FACE_NAMES: [&str; 12] = [
    "Smart Clock",
    "StandBy Dual",
    "Stacked Kinetic",
    "Precision Analog",
    "Solar Horizon",
    "Bedside Night",
    "Color Pop",
    "Flip",
    "Words",
    "Big Hour",
    "Rings",
    "Minimal Analog",
];

pub const FACE_DESCS: [&str; 12] = [
    "Big Xiaomi-style digits with weather and alarm cards",
    "Apple StandBy split clock with glass weather & alarm cards",
    "Xiaomi-style bold stacked hours and minutes",
    "Luxury brushed dial with luminous hands & complications",
    "Sweeping daylight horizon arc with live sun position",
    "True OLED low-luminance crimson night vision clock",
    "Each digit in its own bright color",
    "Retro split-flap cards",
    "The time written out in words",
    "Huge hour with small minutes",
    "Hour, minute and second progress rings",
    "Two hands on plain black",
];

pub struct FaceCtx<'a> {
    pub weather: &'a WeatherData,
    pub next_alarm: Option<String>,
    pub next_alarm_in: Option<String>,
    pub accent: Color32,
    pub use_12h: bool,
    pub show_seconds: bool,
    pub fahrenheit: bool,
    pub timer_text: Option<String>,
    pub compact: bool,
}

fn format_hm(hour24: u32, min: u32, use_12h: bool) -> (String, String, Option<&'static str>) {
    if use_12h {
        let pm = hour24 >= 12;
        let h = match hour24 % 12 {
            0 => 12,
            v => v,
        };
        (format!("{h}"), format!("{min:02}"), Some(if pm { "PM" } else { "AM" }))
    } else {
        (format!("{hour24:02}"), format!("{min:02}"), None)
    }
}

fn draw_shadowed_text(
    p: &Painter,
    pos: egui::Pos2,
    align: Align2,
    text: String,
    font: FontId,
    color: Color32,
    shadow_alpha: f32,
) {
    if shadow_alpha > 0.01 {
        p.text(
            pos + vec2(0.0, 4.0),
            align,
            &text,
            font.clone(),
            Color32::from_black_alpha((shadow_alpha * 255.0) as u8),
        );
    }
    p.text(pos, align, text, font, color);
}

fn draw_status_pill(
    p: &Painter,
    rect: Rect,
    icon_name: &str,
    icon_col: Color32,
    label: &str,
    text_col: Color32,
    font_size: f32,
) {
    glass_card(p, rect, rect.height() * 0.5, None, 0.85);
    let icon_c = pos2(rect.left() + rect.height() * 0.5, rect.center().y);
    draw_icon(p, icon_c, icon_name, icon_col, rect.height() * 0.56);
    p.text(
        pos2(rect.left() + rect.height() * 0.92, rect.center().y),
        Align2::LEFT_CENTER,
        label,
        FontId::proportional(font_size),
        text_col,
    );
}

pub fn draw_face(ui: &egui::Ui, r: Rect, face: usize, fc: &FaceCtx<'_>) {
    let p = ui.painter_at(r);
    match face % FACE_NAMES.len() {
        1 => face_standby_dual(&p, r, fc),
        2 => face_stacked_kinetic(&p, r, fc),
        3 => face_precision_analog(&p, r, fc),
        4 => face_solar_horizon(&p, r, fc),
        5 => face_bedside_night(&p, r, fc),
        n @ 6..=11 => face_extra(&p, r, fc, n),
        _ => face_homeview_float(&p, r, fc),
    }
}

/// 0: Smart Clock: date and weather in the corners, huge time, next alarm below.
fn face_homeview_float(p: &Painter, r: Rect, fc: &FaceCtx<'_>) {
    let now = Local::now();
    let (hh, mm, ampm) = format_hm(now.hour(), now.minute(), fc.use_12h);
    let small = (r.height() * 0.07).clamp(12.0, 28.0);
    let f = FontId::proportional(small);
    let dim = alpha(Color32::WHITE, 0.72);
    p.text(r.left_top() + vec2(8.0, 6.0), Align2::LEFT_TOP, now.format("%a, %d %b").to_string(), f.clone(), dim);
    let temp = fc.weather.format_temp(fc.weather.temp_c, fc.fahrenheit);
    p.text(r.right_top() + vec2(-8.0, 6.0), Align2::RIGHT_TOP, &temp, f.clone(), dim);
    draw_weather_art(p, r.right_top() + vec2(-small * 3.2, small * 0.8), small * 1.3, fc.weather.code, !fc.weather.is_day);
    let size = (r.width() * 0.36).min(r.height() * 0.68);
    p.text(r.center(), Align2::CENTER_CENTER, format!("{hh}:{mm}"), FontId::proportional(size), Color32::WHITE);
    let mut foot = fc.timer_text.clone().or_else(|| fc.next_alarm.as_ref().map(|a| format!("Alarm {a}"))).unwrap_or_default();
    if let Some(ap) = ampm {
        foot = format!("{ap}   {foot}");
    }
    p.text(pos2(r.center().x, r.bottom() - 18.0), Align2::CENTER_BOTTOM, foot, f, fc.accent);
}

/// 6..=11: the extra faces.
fn face_extra(p: &Painter, r: Rect, fc: &FaceCtx<'_>, face: usize) {
    let now = Local::now();
    let (h, m, s) = (now.hour(), now.minute(), now.second());
    let (hh, mm, _) = format_hm(h, m, fc.use_12h);
    let c = r.center();
    let u = r.height().min(r.width() * 0.6);
    let text = |at: egui::Pos2, t: String, size: f32, col: Color32| {
        p.text(at, Align2::CENTER_CENTER, t, FontId::proportional(size), col);
    };
    let ray = |turn: f32, len: f32| c + vec2((turn * std::f32::consts::TAU).sin(), -(turn * std::f32::consts::TAU).cos()) * len;
    match face {
        6 => {
            let cols = [SYSTEM_BLUE, NIGHT_RED, SYSTEM_GOLD, Color32::from_rgb(70, 200, 120)];
            let digits: Vec<char> = format!("{hh:0>2}{mm}").chars().collect();
            for (i, d) in digits.iter().enumerate() {
                let gap = if i > 1 { 0.12 } else { -0.12 };
                text(c + vec2((i as f32 - 1.5 + gap) * u * 0.34, 0.0), d.to_string(), u * 0.7, cols[i]);
            }
        }
        7 => {
            for (side, t) in [(-1.0, hh), (1.0, mm)] {
                let card = Rect::from_center_size(c + vec2(side * u * 0.37, 0.0), vec2(u * 0.68, u * 0.72));
                p.rect_filled(card, cr(18.0), Color32::from_rgb(34, 35, 38));
                text(card.center(), t, u * 0.48, Color32::WHITE);
                p.line_segment([card.left_center(), card.right_center()], Stroke::new(3.0, Color32::BLACK));
            }
        }
        8 => {
            const W: [&str; 20] = ["zero", "one", "two", "three", "four", "five", "six", "seven", "eight", "nine", "ten", "eleven", "twelve", "thirteen", "fourteen", "fifteen", "sixteen", "seventeen", "eighteen", "nineteen"];
            let word = |n: u32| -> String {
                if n < 20 { return W[n as usize].into(); }
                let tens = ["twenty", "thirty", "forty", "fifty"][(n / 10 - 2) as usize];
                if n % 10 == 0 { tens.into() } else { format!("{tens}-{}", W[(n % 10) as usize]) }
            };
            let hour = if fc.use_12h { (h + 11) % 12 + 1 } else { h };
            let min = match m { 0 => "o’clock".into(), 1..=9 => format!("oh {}", word(m)), _ => word(m) };
            text(c - vec2(0.0, u * 0.14), word(hour), u * 0.22, Color32::WHITE);
            text(c + vec2(0.0, u * 0.14), min, u * 0.18, fc.accent);
        }
        9 => {
            text(c - vec2(u * 0.2, 0.0), hh, u * 0.95, fc.accent);
            text(c + vec2(u * 0.55, u * 0.2), mm, u * 0.3, Color32::WHITE);
        }
        10 => {
            for (i, (frac, col)) in [((h % 12) as f32 / 12.0, SYSTEM_BLUE), (m as f32 / 60.0, SYSTEM_GOLD), (s as f32 / 60.0, SYSTEM_ORANGE)].into_iter().enumerate() {
                let rad = u * (0.46 - i as f32 * 0.06);
                p.circle_stroke(c, rad, Stroke::new(u * 0.035, alpha(col, 0.18)));
                let pts: Vec<_> = (0..=80).map(|k| ray(frac * k as f32 / 80.0, rad)).collect();
                p.add(egui::Shape::line(pts, Stroke::new(u * 0.035, col)));
            }
            text(c, format!("{hh}:{mm}"), u * 0.16, Color32::WHITE);
        }
        _ => {
            p.line_segment([c, ray(((h % 12) as f32 + m as f32 / 60.0) / 12.0, u * 0.27)], Stroke::new(u * 0.035, Color32::WHITE));
            p.line_segment([c, ray(m as f32 / 60.0, u * 0.45)], Stroke::new(u * 0.022, fc.accent));
            p.circle_filled(c, u * 0.028, Color32::WHITE);
        }
    }
}

/// 1: StandBy Dual — Apple StandBy split landscape modules (Clock | Weather + Alarm/Date).
fn face_standby_dual(p: &Painter, r: Rect, fc: &FaceCtx<'_>) {
    let now = Local::now();
    let (hh, mm, ampm) = format_hm(now.hour(), now.minute(), fc.use_12h);
    let pad = (r.width().min(r.height()) * 0.045).clamp(10.0, 26.0);
    let gap = pad * 0.85;
    let landscape = r.width() > r.height() * 1.05;

    let (left_r, right_r) = if landscape {
        let w = (r.width() - gap) * 0.52;
        let rw = r.width() - gap - w;
        (
            Rect::from_min_size(r.left_top(), vec2(w, r.height())),
            Rect::from_min_size(pos2(r.left() + w + gap, r.top()), vec2(rw, r.height())),
        )
    } else {
        let h = (r.height() - gap) * 0.50;
        let rh = r.height() - gap - h;
        (
            Rect::from_min_size(r.left_top(), vec2(r.width(), h)),
            Rect::from_min_size(pos2(r.left(), r.top() + h + gap), vec2(r.width(), rh)),
        )
    };

    // Left glass card: Bold StandBy clock
    let card_rad = (left_r.width().min(left_r.height()) * 0.14).clamp(20.0, 42.0);
    glass_card(p, left_r, card_rad, Some(fc.accent), 0.72);
    let lunit = left_r.width().min(left_r.height());
    let big_s = (lunit * 0.38).min(left_r.width() * 0.38);

    draw_shadowed_text(
        p,
        pos2(left_r.center().x, left_r.center().y - big_s * 0.36),
        Align2::CENTER_CENTER,
        hh,
        FontId::proportional(big_s),
        Color32::WHITE,
        0.35,
    );
    draw_shadowed_text(
        p,
        pos2(left_r.center().x, left_r.center().y + big_s * 0.36),
        Align2::CENTER_CENTER,
        mm,
        FontId::proportional(big_s),
        mix_color(Color32::WHITE, fc.accent, 0.72),
        0.35,
    );

    let foot_y = left_r.bottom() - lunit * 0.10;
    let date_label = match ampm {
        Some(ap) => format!("{}  ·  {ap}", now.format("%a %d %b")),
        None => now.format("%A, %d %b").to_string(),
    };
    p.text(
        pos2(left_r.center().x, foot_y),
        Align2::CENTER_CENTER,
        date_label,
        FontId::proportional((lunit * 0.068).clamp(12.0, 20.0)),
        alpha(Color32::WHITE, 0.72),
    );

    if fc.show_seconds {
        let sec_f = now.second() as f32 / 60.0;
        let bar_w = left_r.width() * 0.56;
        let br = Rect::from_center_size(pos2(left_r.center().x, left_r.top() + lunit * 0.085), vec2(bar_w, 3.0));
        p.rect_filled(br, cr(2.0), alpha(Color32::WHITE, 0.14));
        p.rect_filled(Rect::from_min_size(br.left_top(), vec2(bar_w * sec_f, 3.0)), cr(2.0), fc.accent);
    }

    // Right column: Weather module (top) + Alarm / Today Calendar module (bottom)
    let split_gap = gap * 0.75;
    let w_h = (right_r.height() - split_gap) * 0.54;
    let weather_r = Rect::from_min_size(right_r.left_top(), vec2(right_r.width(), w_h));
    let bottom_r = Rect::from_min_size(
        pos2(right_r.left(), weather_r.bottom() + split_gap),
        vec2(right_r.width(), right_r.height() - w_h - split_gap),
    );
    let rrad = (weather_r.height() * 0.22).clamp(18.0, 34.0);

    // Weather Module
    glass_card(p, weather_r, rrad, Some(SYSTEM_BLUE), 0.92);
    let wp = (weather_r.height() * 0.12).clamp(12.0, 22.0);
    let art_sz = (weather_r.height() * 0.44).clamp(32.0, 74.0);
    draw_weather_art(
        p,
        pos2(weather_r.right() - wp - art_sz * 0.55, weather_r.center().y - weather_r.height() * 0.06),
        art_sz,
        fc.weather.code,
        !fc.weather.is_day,
    );
    p.text(
        pos2(weather_r.left() + wp, weather_r.top() + wp * 1.15),
        Align2::LEFT_CENTER,
        if fc.weather.loaded { fc.weather.city.clone() } else { "Weather".into() },
        FontId::proportional((weather_r.height() * 0.11).clamp(12.0, 20.0)),
        alpha(Color32::WHITE, 0.78),
    );
    p.text(
        pos2(weather_r.left() + wp, weather_r.center().y + weather_r.height() * 0.02),
        Align2::LEFT_CENTER,
        fc.weather.format_temp(fc.weather.temp_c, fc.fahrenheit),
        FontId::proportional((weather_r.height() * 0.34).clamp(24.0, 56.0)),
        Color32::WHITE,
    );
    let desc = if fc.weather.loaded {
        format!(
            "{}  ·  H {} L {}",
            fc.weather.sky,
            fc.weather.format_temp(fc.weather.high_c, fc.fahrenheit),
            fc.weather.format_temp(fc.weather.low_c, fc.fahrenheit)
        )
    } else {
        fc.weather.status.clone()
    };
    p.text(
        pos2(weather_r.left() + wp, weather_r.bottom() - wp * 1.1),
        Align2::LEFT_CENTER,
        desc,
        FontId::proportional((weather_r.height() * 0.095).clamp(11.0, 17.0)),
        alpha(Color32::WHITE, 0.62),
    );

    // Bottom Module: Timer (if active) > Next Alarm > Calendar Day card
    if let Some(t) = &fc.timer_text {
        glass_card(p, bottom_r, rrad, Some(SYSTEM_ORANGE), 0.95);
        let bp = (bottom_r.height() * 0.14).clamp(12.0, 20.0);
        draw_icon(
            p,
            pos2(bottom_r.left() + bp + 14.0, bottom_r.center().y),
            "Timer",
            SYSTEM_ORANGE,
            (bottom_r.height() * 0.28).clamp(18.0, 32.0),
        );
        p.text(
            pos2(bottom_r.left() + bp + 44.0, bottom_r.center().y - bottom_r.height() * 0.13),
            Align2::LEFT_CENTER,
            "LIVE TIMER",
            FontId::proportional((bottom_r.height() * 0.10).clamp(10.0, 14.0)),
            SYSTEM_ORANGE,
        );
        p.text(
            pos2(bottom_r.left() + bp + 44.0, bottom_r.center().y + bottom_r.height() * 0.11),
            Align2::LEFT_CENTER,
            t,
            FontId::proportional((bottom_r.height() * 0.28).clamp(20.0, 40.0)),
            Color32::WHITE,
        );
    } else if let Some(alarm) = &fc.next_alarm {
        glass_card(p, bottom_r, rrad, Some(SYSTEM_ORANGE), 0.90);
        let bp = (bottom_r.height() * 0.14).clamp(12.0, 20.0);
        draw_icon(
            p,
            pos2(bottom_r.left() + bp + 14.0, bottom_r.center().y),
            "Alarms",
            SYSTEM_ORANGE,
            (bottom_r.height() * 0.26).clamp(18.0, 30.0),
        );
        p.text(
            pos2(bottom_r.left() + bp + 44.0, bottom_r.center().y - bottom_r.height() * 0.15),
            Align2::LEFT_CENTER,
            "NEXT ALARM",
            FontId::proportional((bottom_r.height() * 0.105).clamp(10.0, 14.0)),
            SYSTEM_ORANGE,
        );
        p.text(
            pos2(bottom_r.left() + bp + 44.0, bottom_r.center().y + bottom_r.height() * 0.10),
            Align2::LEFT_CENTER,
            alarm,
            FontId::proportional((bottom_r.height() * 0.29).clamp(20.0, 42.0)),
            Color32::WHITE,
        );
        if let Some(eta) = &fc.next_alarm_in {
            p.text(
                pos2(bottom_r.right() - bp, bottom_r.center().y),
                Align2::RIGHT_CENTER,
                eta,
                FontId::proportional((bottom_r.height() * 0.12).clamp(11.0, 18.0)),
                alpha(Color32::WHITE, 0.65),
            );
        }
    } else {
        glass_card(p, bottom_r, rrad, Some(Color32::from_rgb(255, 86, 98)), 0.85);
        let bp = (bottom_r.height() * 0.14).clamp(12.0, 20.0);
        p.text(
            pos2(bottom_r.left() + bp, bottom_r.top() + bottom_r.height() * 0.26),
            Align2::LEFT_CENTER,
            now.format("%A").to_string().to_uppercase(),
            FontId::proportional((bottom_r.height() * 0.12).clamp(11.0, 16.0)),
            Color32::from_rgb(255, 98, 108),
        );
        p.text(
            pos2(bottom_r.left() + bp, bottom_r.center().y + bottom_r.height() * 0.11),
            Align2::LEFT_CENTER,
            now.format("%d %B").to_string(),
            FontId::proportional((bottom_r.height() * 0.28).clamp(20.0, 38.0)),
            Color32::WHITE,
        );
        p.text(
            pos2(bottom_r.right() - bp, bottom_r.center().y),
            Align2::RIGHT_CENTER,
            "No alarm",
            FontId::proportional((bottom_r.height() * 0.12).clamp(11.0, 16.0)),
            alpha(Color32::WHITE, 0.45),
        );
    }
}

/// 2: Stacked Kinetic — Xiaomi Smart Clock signature bold editorial stacked numerals.
fn face_stacked_kinetic(p: &Painter, r: Rect, fc: &FaceCtx<'_>) {
    let now = Local::now();
    let (hh, mm, ampm) = format_hm(now.hour(), now.minute(), fc.use_12h);
    let unit = r.width().min(r.height());
    let landscape = r.width() > r.height() * 1.15;

    let digits_cx = if landscape { r.center().x - r.width() * 0.12 } else { r.center().x };
    let big_s = (unit * 0.50).clamp(48.0, 280.0);

    // Subtle glowing accent bar between hours & minutes
    let bar_w = (big_s * 0.48).clamp(40.0, 150.0);
    p.rect_filled(
        Rect::from_center_size(pos2(digits_cx, r.center().y), vec2(bar_w, 4.0)),
        cr(2.0),
        alpha(fc.accent, 0.65),
    );

    draw_shadowed_text(
        p,
        pos2(digits_cx, r.center().y - big_s * 0.42),
        Align2::CENTER_CENTER,
        hh,
        FontId::proportional(big_s),
        Color32::WHITE,
        0.4,
    );
    draw_shadowed_text(
        p,
        pos2(digits_cx, r.center().y + big_s * 0.44),
        Align2::CENTER_CENTER,
        mm,
        FontId::proportional(big_s),
        fc.accent,
        0.35,
    );

    // Right rail metadata in landscape, bottom metadata in portrait
    if landscape {
        let rx = digits_cx + big_s * 0.72;
        let ry = r.center().y;
        let rw = (r.right() - rx - 16.0).max(120.0);
        let card = Rect::from_center_size(pos2(rx + rw * 0.46, ry), vec2(rw.min(240.0), unit * 0.58));
        glass_card(p, card, 26.0, None, 0.80);

        let lx = card.left() + 20.0;
        p.text(
            pos2(lx, card.top() + card.height() * 0.18),
            Align2::LEFT_CENTER,
            now.format("%A").to_string().to_uppercase(),
            FontId::proportional((unit * 0.042).clamp(11.0, 16.0)),
            fc.accent,
        );
        p.text(
            pos2(lx, card.top() + card.height() * 0.34),
            Align2::LEFT_CENTER,
            now.format("%d %b").to_string(),
            FontId::proportional((unit * 0.072).clamp(18.0, 30.0)),
            Color32::WHITE,
        );
        if let Some(ap) = ampm {
            p.text(
                pos2(card.right() - 18.0, card.top() + card.height() * 0.18),
                Align2::RIGHT_CENTER,
                ap,
                FontId::proportional((unit * 0.042).clamp(11.0, 16.0)),
                alpha(Color32::WHITE, 0.6),
            );
        }
        p.line_segment(
            [
                pos2(lx, card.center().y + 2.0),
                pos2(card.right() - 20.0, card.center().y + 2.0),
            ],
            Stroke::new(1.0, alpha(Color32::WHITE, 0.12)),
        );
        if fc.weather.loaded {
            draw_weather_art(
                p,
                pos2(lx + 20.0, card.top() + card.height() * 0.68),
                (unit * 0.095).clamp(28.0, 42.0),
                fc.weather.code,
                !fc.weather.is_day,
            );
            p.text(
                pos2(lx + 52.0, card.top() + card.height() * 0.68),
                Align2::LEFT_CENTER,
                fc.weather.format_temp(fc.weather.temp_c, fc.fahrenheit),
                FontId::proportional((unit * 0.075).clamp(18.0, 30.0)),
                Color32::WHITE,
            );
        }
        let alarm_txt = fc.next_alarm.clone().unwrap_or_else(|| "No alarm".into());
        p.text(
            pos2(lx, card.bottom() - card.height() * 0.12),
            Align2::LEFT_CENTER,
            format!("Alarm  ·  {alarm_txt}"),
            FontId::proportional((unit * 0.042).clamp(11.0, 16.0)),
            alpha(Color32::WHITE, 0.65),
        );
    } else {
        p.text(
            pos2(r.center().x, r.bottom() - unit * 0.14),
            Align2::CENTER_CENTER,
            format!(
                "{}  ·  {}",
                now.format("%a, %d %b"),
                if fc.weather.loaded {
                    fc.weather.format_temp(fc.weather.temp_c, fc.fahrenheit)
                } else {
                    "".into()
                }
            ),
            FontId::proportional((unit * 0.062).clamp(14.0, 24.0)),
            alpha(Color32::WHITE, 0.72),
        );
    }
}

/// 3: Precision Analog — Luxury brushed bezel, ticks, tapered hands & complications.
fn face_precision_analog(p: &Painter, r: Rect, fc: &FaceCtx<'_>) {
    let now = Local::now();
    let unit = r.width().min(r.height());
    let c = pos2(r.center().x, r.center().y - unit * 0.01);
    let rad = unit * 0.42;

    // Dial translucent frosted disc
    p.circle_filled(c, rad, alpha(Color32::from_rgb(12, 16, 26), 0.56));
    p.circle_stroke(c, rad, Stroke::new((rad * 0.022).max(1.5), alpha(Color32::WHITE, 0.22)));
    p.circle_stroke(c, rad * 0.94, Stroke::new(1.0, alpha(Color32::WHITE, 0.08)));

    // 60 minute ticks + 12 hour markers
    for i in 0..60 {
        let a = (i as f32 / 60.0) * std::f32::consts::TAU;
        let (sa, ca) = a.sin_cos();
        let is_hour = i % 5 == 0;
        let outer = rad * 0.90;
        let inner = if is_hour { rad * 0.78 } else { rad * 0.85 };
        let w = if is_hour { (rad * 0.026).max(2.0) } else { (rad * 0.01).max(1.0) };
        let col = if is_hour {
            alpha(Color32::WHITE, 0.92)
        } else {
            alpha(Color32::WHITE, 0.34)
        };
        p.line_segment(
            [pos2(c.x + sa * inner, c.y - ca * inner), pos2(c.x + sa * outer, c.y - ca * outer)],
            Stroke::new(w, col),
        );
    }

    // Crisp cardinal numerals
    for (num, angle_idx) in [("12", 0.0_f32), ("3", 0.25), ("6", 0.5), ("9", 0.75)] {
        let a = angle_idx * std::f32::consts::TAU;
        let pos = pos2(c.x + a.sin() * rad * 0.65, c.y - a.cos() * rad * 0.65);
        p.text(
            pos,
            Align2::CENTER_CENTER,
            num,
            FontId::proportional((rad * 0.16).clamp(13.0, 32.0)),
            alpha(Color32::WHITE, 0.88),
        );
    }

    // Complication: Day/Date pill at 3 o'clock inner or bottom sub-dial
    let comp_w = (rad * 0.50).clamp(54.0, 96.0);
    let comp_h = (rad * 0.19).clamp(22.0, 34.0);
    let comp_r = Rect::from_center_size(pos2(c.x, c.y + rad * 0.35), vec2(comp_w, comp_h));
    p.rect_filled(comp_r, cr(comp_h * 0.5), alpha(Color32::WHITE, 0.08));
    p.rect_stroke(comp_r, cr(comp_h * 0.5), Stroke::new(1.0, alpha(Color32::WHITE, 0.14)), StrokeKind::Inside);
    p.text(
        comp_r.center(),
        Align2::CENTER_CENTER,
        now.format("%a %d").to_string().to_uppercase(),
        FontId::proportional((comp_h * 0.48).clamp(10.0, 15.0)),
        alpha(Color32::WHITE, 0.85),
    );

    if fc.weather.loaded && !fc.compact {
        p.text(
            pos2(c.x, c.y - rad * 0.32),
            Align2::CENTER_CENTER,
            format!("{}  {}", fc.weather.format_temp(fc.weather.temp_c, fc.fahrenheit), fc.weather.sky),
            FontId::proportional((rad * 0.095).clamp(11.0, 18.0)),
            alpha(fc.accent, 0.85),
        );
    }

    // Hands with smooth sweeping seconds
    let secs = now.second() as f32 + now.nanosecond() as f32 / 1_000_000_000.0;
    let mins = now.minute() as f32 + secs / 60.0;
    let hrs = (now.hour() % 12) as f32 + mins / 60.0;

    let hand = |turn: f32, len: f32, tail: f32, w: f32, col: Color32| {
        let a = turn * std::f32::consts::TAU;
        let (sa, ca) = a.sin_cos();
        let tip = pos2(c.x + sa * len, c.y - ca * len);
        let back = pos2(c.x - sa * tail, c.y + ca * tail);
        p.line_segment([back + vec2(0.0, 2.5), tip + vec2(0.0, 2.5)], Stroke::new(w + 1.0, Color32::from_black_alpha(95)));
        p.line_segment([back, tip], Stroke::new(w, col));
    };

    hand(hrs / 12.0, rad * 0.48, rad * 0.08, (rad * 0.052).max(3.5), Color32::WHITE);
    hand(mins / 60.0, rad * 0.72, rad * 0.10, (rad * 0.036).max(2.5), mix_color(Color32::WHITE, fc.accent, 0.25));
    if fc.show_seconds || !fc.compact {
        hand(secs / 60.0, rad * 0.82, rad * 0.18, (rad * 0.015).max(1.5), SYSTEM_ORANGE);
    }

    // Luminous center jewel cap
    p.circle_filled(c, (rad * 0.052).max(4.5), Color32::WHITE);
    p.circle_filled(c, (rad * 0.024).max(2.2), SYSTEM_ORANGE);
}

/// 4: Solar Horizon — Sweeping sunrise/daylight arc with live sun/moon position.
fn face_solar_horizon(p: &Painter, r: Rect, fc: &FaceCtx<'_>) {
    let now = Local::now();
    let (hh, mm, ampm) = format_hm(now.hour(), now.minute(), fc.use_12h);
    let unit = r.width().min(r.height());
    let span = (r.width() * 0.82).min(unit * 1.55);

    // Horizon line near lower third
    let hy = r.top() + r.height() * 0.72;
    let left_x = r.center().x - span * 0.5;
    let right_x = r.center().x + span * 0.5;
    let arc_h = (r.height() * 0.42).min(span * 0.34);

    // Subtle warm glow under horizon
    let glow_r = Rect::from_min_max(pos2(r.left(), hy), pos2(r.right(), r.bottom()));
    p.rect_filled(glow_r, cr(0.0), alpha(SYSTEM_GOLD, 0.045));
    p.line_segment([pos2(left_x - 20.0, hy), pos2(right_x + 20.0, hy)], Stroke::new(1.5, alpha(Color32::WHITE, 0.22)));

    // Compute progress from 06:00 to 20:00 (clamped) or moon arc overnight
    let hr_f = now.hour() as f32 + now.minute() as f32 / 60.0;
    let is_day_arc = (6.0..20.0).contains(&hr_f);
    let prog = if is_day_arc {
        ((hr_f - 6.0) / 14.0).clamp(0.0, 1.0)
    } else {
        let night_h = if hr_f >= 20.0 { hr_f - 20.0 } else { hr_f + 4.0 };
        (night_h / 10.0).clamp(0.0, 1.0)
    };

    // Draw smooth parabolic horizon arc
    let steps = 48usize;
    let mut track = Vec::with_capacity(steps + 1);
    let mut done = Vec::with_capacity(steps + 1);
    for i in 0..=steps {
        let t = i as f32 / steps as f32;
        let x = left_x + span * t;
        let y = hy - (t * std::f32::consts::PI).sin() * arc_h;
        track.push(pos2(x, y));
        if t <= prog {
            done.push(pos2(x, y));
        }
    }
    p.add(egui::Shape::line(track, Stroke::new(2.0, alpha(Color32::WHITE, 0.16))));
    let arc_col = if is_day_arc { SYSTEM_GOLD } else { Color32::from_rgb(160, 198, 255) };
    if done.len() >= 2 {
        p.add(egui::Shape::line(done, Stroke::new(3.5, alpha(arc_col, 0.90))));
    }

    // Glowing orb positioned along the arc
    let ox = left_x + span * prog;
    let oy = hy - (prog * std::f32::consts::PI).sin() * arc_h;
    p.circle_filled(pos2(ox, oy), unit * 0.055, alpha(arc_col, 0.18));
    p.circle_filled(pos2(ox, oy), unit * 0.032, alpha(arc_col, 0.36));
    p.circle_filled(pos2(ox, oy), unit * 0.018, Color32::WHITE);

    // Centered clock below top curve / floating cleanly above horizon
    let big_s = (unit * 0.36).min(r.width() * 0.22);
    let time_y = hy - arc_h * 0.36;
    draw_shadowed_text(
        p,
        pos2(r.center().x, time_y),
        Align2::CENTER_CENTER,
        format!("{hh}:{mm}"),
        FontId::proportional(big_s),
        Color32::WHITE,
        0.4,
    );
    if let Some(ap) = ampm {
        p.text(
            pos2(r.center().x + big_s * 1.15, time_y - big_s * 0.16),
            Align2::LEFT_CENTER,
            ap,
            FontId::proportional((big_s * 0.18).clamp(12.0, 22.0)),
            alpha(arc_col, 0.9),
        );
    }

    // Below horizon metadata strip
    let my = hy + (r.bottom() - hy) * 0.42;
    p.text(
        pos2(left_x + 4.0, hy + 16.0),
        Align2::LEFT_CENTER,
        if is_day_arc { "06:00" } else { "20:00" },
        FontId::proportional((unit * 0.038).clamp(11.0, 15.0)),
        alpha(Color32::WHITE, 0.42),
    );
    p.text(
        pos2(right_x - 4.0, hy + 16.0),
        Align2::RIGHT_CENTER,
        if is_day_arc { "20:00" } else { "06:00" },
        FontId::proportional((unit * 0.038).clamp(11.0, 15.0)),
        alpha(Color32::WHITE, 0.42),
    );

    let sub = if fc.weather.loaded {
        format!(
            "{}   ·   {}  {}   ·   {}",
            now.format("%A, %d %b"),
            fc.weather.format_temp(fc.weather.temp_c, fc.fahrenheit),
            fc.weather.sky,
            fc.next_alarm.clone().unwrap_or_else(|| "No alarm".into())
        )
    } else {
        now.format("%A, %d %B").to_string()
    };
    p.text(
        pos2(r.center().x, my),
        Align2::CENTER_CENTER,
        sub,
        FontId::proportional((unit * 0.048).clamp(12.0, 19.0)),
        alpha(Color32::WHITE, 0.72),
    );
}

/// 5: Bedside Night — True OLED pure-black + low-luminance crimson night vision clock.
fn face_bedside_night(p: &Painter, r: Rect, fc: &FaceCtx<'_>) {
    let now = Local::now();
    let (hh, mm, ampm) = format_hm(now.hour(), now.minute(), fc.use_12h);
    let unit = r.width().min(r.height());
    let big_s = (unit * 0.46).min(r.width() * 0.27);
    let c = r.center();

    p.text(
        c - vec2(0.0, unit * 0.03),
        Align2::CENTER_CENTER,
        format!("{hh}:{mm}"),
        FontId::proportional(big_s),
        NIGHT_RED,
    );

    let date_txt = match ampm {
        Some(ap) => format!("{}  ·  {ap}", now.format("%A, %d %B")),
        None => now.format("%A, %d %B").to_string(),
    };
    p.text(
        c + vec2(0.0, big_s * 0.50),
        Align2::CENTER_CENTER,
        date_txt,
        FontId::proportional((unit * 0.058).clamp(13.0, 22.0)),
        NIGHT_RED_DIM,
    );

    if let Some(alarm) = &fc.next_alarm {
        p.text(
            c + vec2(0.0, big_s * 0.72),
            Align2::CENTER_CENTER,
            format!("Alarm  {alarm}"),
            FontId::proportional((unit * 0.046).clamp(12.0, 18.0)),
            alpha(NIGHT_RED, 0.65),
        );
    }

    if fc.show_seconds {
        draw_arc(
            p,
            pos2(r.center().x, r.top() + unit * 0.075),
            unit * 0.025,
            0.0,
            now.second() as f32 / 60.0,
            Stroke::new(2.0, NIGHT_RED_DIM),
            24,
        );
    }
}
