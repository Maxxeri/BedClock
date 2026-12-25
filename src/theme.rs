use eframe::egui::{self, pos2, vec2, Color32, CornerRadius, Painter, Pos2, Rect, Shadow, Stroke, StrokeKind};

pub const ACCENT_NAMES: [&str; 6] = [
    "Pure White",
    "Solar Amber",
    "Ice Blue",
    "Aurora Mint",
    "Warm Rose",
    "Titanium Gold",
];

pub const ACCENTS: [Color32; 6] = [
    Color32::from_rgb(245, 247, 252),
    Color32::from_rgb(255, 168, 58),
    Color32::from_rgb(100, 198, 255),
    Color32::from_rgb(98, 232, 168),
    Color32::from_rgb(255, 126, 158),
    Color32::from_rgb(228, 198, 134),
];

pub const NIGHT_RED: Color32 = Color32::from_rgb(212, 52, 38);
pub const NIGHT_RED_DIM: Color32 = Color32::from_rgb(138, 34, 24);
pub const SYSTEM_ORANGE: Color32 = Color32::from_rgb(255, 159, 10);
pub const SYSTEM_BLUE: Color32 = Color32::from_rgb(56, 168, 255);
pub const SYSTEM_PINK: Color32 = Color32::from_rgb(255, 79, 129);
pub const SYSTEM_PURPLE: Color32 = Color32::from_rgb(154, 114, 255);
pub const SYSTEM_TEAL: Color32 = Color32::from_rgb(48, 209, 192);
pub const SYSTEM_GOLD: Color32 = Color32::from_rgb(245, 194, 66);
pub const SYSTEM_SLATE: Color32 = Color32::from_rgb(136, 146, 168);

pub fn alpha(c: Color32, a: f32) -> Color32 {
    let u = (a.clamp(0.0, 1.0) * 255.0) as u8;
    Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), u)
}

pub fn mix_color(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let lerp = |x: u8, y: u8| -> u8 { (x as f32 + (y as f32 - x as f32) * t).round() as u8 };
    Color32::from_rgba_unmultiplied(
        lerp(a.r(), b.r()),
        lerp(a.g(), b.g()),
        lerp(a.b(), b.b()),
        lerp(a.a(), b.a()),
    )
}

pub fn cr(r: f32) -> CornerRadius {
    CornerRadius::same(r.clamp(0.0, 255.0) as u8)
}

pub fn hue(name: &str) -> Color32 {
    match name {
        "Alarms" => SYSTEM_ORANGE,
        "Timer" => SYSTEM_PINK,
        "Weather" => SYSTEM_BLUE,
        "Night" => SYSTEM_PURPLE,
        "Bright" => SYSTEM_GOLD,
        "Volume" => SYSTEM_TEAL,
        "Faces" => Color32::from_rgb(94, 190, 255),
        _ => SYSTEM_SLATE,
    }
}

/// Smart Clock tile: solid dark fill with a faint rim. A tint colors the fill.
pub fn glass_card(p: &Painter, rect: Rect, radius: f32, tint: Option<Color32>, strength: f32) {
    let base = Color32::from_rgb(30, 32, 36);
    let fill = match tint {
        Some(t) => mix_color(base, t, 0.24),
        None => base,
    };
    let k = strength.clamp(0.0, 1.0);
    p.rect_filled(rect, cr(radius), alpha(fill, 0.94 * k));
    // Hairline rim so tiles lift off the black background
    p.rect_stroke(rect, cr(radius), Stroke::new(1.0, alpha(Color32::WHITE, 0.07 * k)), StrokeKind::Inside);
}

/// Active / colored glass pill button surface.
pub fn tinted_pill(p: &Painter, rect: Rect, radius: f32, fill: Color32, active: bool) {
    let rad = cr(radius);
    if active {
        let glow = Shadow {
            offset: [0, 3],
            blur: 14,
            spread: 0,
            color: alpha(fill, 0.42),
        };
        p.add(glow.as_shape(rect, rad));
        p.rect_filled(rect, rad, alpha(fill, 0.90));
        p.rect_stroke(rect, rad, Stroke::new(1.0, alpha(Color32::WHITE, 0.32)), StrokeKind::Inside);
    } else {
        p.rect_filled(rect, rad, alpha(Color32::from_rgb(36, 40, 52), 0.62));
        p.rect_stroke(rect, rad, Stroke::new(1.0, alpha(Color32::WHITE, 0.14)), StrokeKind::Inside);
    }
}

/// Smooth iOS / HomeView pill toggle switch.
pub fn draw_toggle(p: &Painter, rect: Rect, anim_x: f32, on_col: Color32) {
    let h = rect.height();
    let rad = cr(h * 0.5);
    let track = mix_color(Color32::from_rgba_unmultiplied(120, 128, 145, 95), on_col, anim_x);
    p.rect_filled(rect, rad, track);
    p.rect_stroke(rect, rad, Stroke::new(1.0, alpha(Color32::WHITE, 0.14)), StrokeKind::Inside);
    let pad = 3.0;
    let r = (h * 0.5 - pad).max(4.0);
    let travel = (rect.width() - h).max(0.0);
    let knob = pos2(rect.left() + pad + r + travel * anim_x, rect.center().y);
    p.circle_filled(knob + vec2(0.0, 1.5), r, Color32::from_black_alpha(65));
    p.circle_filled(knob, r, Color32::WHITE);
}

/// Circular arc stroke helper (radians, 0 = 12 o'clock clockwise).
pub fn draw_arc(
    p: &Painter,
    center: Pos2,
    radius: f32,
    start_frac: f32,
    end_frac: f32,
    stroke: Stroke,
    steps: usize,
) {
    let n = steps.max(4);
    let mut pts = Vec::with_capacity(n + 1);
    for i in 0..=n {
        let t = i as f32 / n as f32;
        let a = (start_frac + (end_frac - start_frac) * t) * std::f32::consts::TAU;
        pts.push(pos2(center.x + a.sin() * radius, center.y - a.cos() * radius));
    }
    p.add(egui::Shape::line(pts, stroke));
}

/// Vector icon set scaled cleanly to `size` (radius-ish scale around `c`).
pub fn draw_icon(p: &Painter, c: Pos2, name: &str, col: Color32, size: f32) {
    let s = size / 18.0;
    let pen = Stroke::new((2.2 * s).max(1.4), col);
    let thin = Stroke::new((1.6 * s).max(1.1), col);
    let l = |ax: f32, ay: f32, bx: f32, by: f32| {
        p.line_segment([c + vec2(ax * s, ay * s), c + vec2(bx * s, by * s)], pen);
    };
    match name {
        "Clock" => {
            p.circle_stroke(c, 12.5 * s, pen);
            l(0.0, 0.0, 0.0, -7.0);
            l(0.0, 0.0, 5.5, 3.0);
        }
        "Alarms" => {
            p.circle_stroke(c + vec2(0.0, 1.5 * s), 10.5 * s, pen);
            l(0.0, -4.5, 0.0, 1.5);
            l(0.0, 1.5, 4.5, 4.5);
            l(-12.5, -7.5, -7.5, -12.0);
            l(12.5, -7.5, 7.5, -12.0);
            l(-7.0, 10.5, -9.5, 13.5);
            l(7.0, 10.5, 9.5, 13.5);
        }
        "Timer" => {
            p.circle_stroke(c + vec2(0.0, 1.5 * s), 10.5 * s, pen);
            l(-4.0, -12.5, 4.0, -12.5);
            l(0.0, -12.5, 0.0, -9.0);
            l(0.0, 1.5, 5.0, -4.0);
            l(9.5, -7.5, 12.0, -10.0);
        }
        "Weather" => {
            p.circle_filled(c + vec2(-3.0 * s, -4.0 * s), 5.8 * s, col);
            p.circle_filled(c + vec2(-4.0 * s, 4.0 * s), 6.2 * s, col);
            p.circle_filled(c + vec2(3.5 * s, 2.5 * s), 7.2 * s, col);
            p.rect_filled(
                Rect::from_min_max(c + vec2(-4.5 * s, 2.0 * s), c + vec2(8.0 * s, 10.2 * s)),
                cr(4.0 * s),
                col,
            );
        }
        "Home" => {
            l(-11.5, -1.0, 0.0, -11.5);
            l(0.0, -11.5, 11.5, -1.0);
            l(-8.5, -2.5, -8.5, 10.5);
            l(8.5, -2.5, 8.5, 10.5);
            l(-8.5, 10.5, 8.5, 10.5);
            l(-2.5, 10.5, -2.5, 4.0);
            l(2.5, 10.5, 2.5, 4.0);
            l(-2.5, 4.0, 2.5, 4.0);
        }
        "Night" => {
            p.circle_filled(c, 10.5 * s, col);
            p.circle_filled(c + vec2(5.2 * s, -3.8 * s), 8.8 * s, Color32::from_rgb(20, 22, 34));
        }
        "NightCut" => {
            // Crescent constructed as clean stroke arc + inner curve
            draw_arc(p, c, 9.5 * s, 0.14, 0.90, Stroke::new((2.6 * s).max(1.6), col), 18);
            draw_arc(p, c + vec2(4.2 * s, -2.8 * s), 7.6 * s, 0.17, 0.85, thin, 16);
        }
        "Bright" => {
            p.circle_stroke(c, 5.5 * s, pen);
            for i in 0..8 {
                let (sy, cx) = (i as f32 * std::f32::consts::FRAC_PI_4).sin_cos();
                l(cx * 9.0, sy * 9.0, cx * 13.0, sy * 13.0);
            }
        }
        "Volume" => {
            let sp = vec![
                c + vec2(-10.5 * s, -4.0 * s),
                c + vec2(-5.5 * s, -4.0 * s),
                c + vec2(0.5 * s, -9.5 * s),
                c + vec2(0.5 * s, 9.5 * s),
                c + vec2(-5.5 * s, 4.0 * s),
                c + vec2(-10.5 * s, 4.0 * s),
            ];
            p.add(egui::Shape::convex_polygon(sp, col, Stroke::NONE));
            draw_arc(p, c + vec2(0.5 * s, 0.0), 6.2 * s, 0.14, 0.36, thin, 8);
            draw_arc(p, c + vec2(0.5 * s, 0.0), 10.2 * s, 0.12, 0.38, thin, 10);
        }
        "Faces" => {
            let r = Rect::from_center_size(c, vec2(21.0 * s, 21.0 * s));
            p.rect_stroke(r, cr(5.0 * s), pen, StrokeKind::Inside);
            p.circle_stroke(c, 5.5 * s, thin);
            l(0.0, 0.0, 0.0, -3.5);
            l(0.0, 0.0, 3.0, 1.5);
        }
        "Plus" => {
            l(-9.0, 0.0, 9.0, 0.0);
            l(0.0, -9.0, 0.0, 9.0);
        }
        "Refresh" => {
            draw_arc(p, c, 9.5 * s, 0.12, 0.90, pen, 18);
            l(6.0, -9.5, 9.5, -5.0);
            l(9.5, -5.0, 4.0, -4.5);
        }
        _ => {
            // Sliders / More / Settings icon
            l(-10.0, -6.5, 10.0, -6.5);
            l(-10.0, 0.0, 10.0, 0.0);
            l(-10.0, 6.5, 10.0, 6.5);
            p.circle_filled(c + vec2(-3.5 * s, -6.5 * s), 2.8 * s, col);
            p.circle_filled(c + vec2(4.0 * s, 0.0), 2.8 * s, col);
            p.circle_filled(c + vec2(-1.5 * s, 6.5 * s), 2.8 * s, col);
        }
    }
}

/// Draw crisp custom vector weather artwork scaled cleanly for Weather page, StandBy Dual, and HomeView.
pub fn draw_weather_art(p: &Painter, c: Pos2, size: f32, code: u64, is_night: bool) {
    let s = size / 64.0;
    let draw_cloud = |off: egui::Vec2, scale: f32, col: Color32| {
        let b = c + off * s;
        let k = s * scale;
        p.circle_filled(b + vec2(-14.0 * k, 4.0 * k), 11.5 * k, col);
        p.circle_filled(b + vec2(12.0 * k, 5.0 * k), 10.0 * k, col);
        p.circle_filled(b + vec2(-1.0 * k, -4.0 * k), 14.5 * k, col);
        p.rect_filled(
            Rect::from_min_max(b + vec2(-16.0 * k, 3.0 * k), b + vec2(14.0 * k, 15.5 * k)),
            cr(6.0 * k),
            col,
        );
    };
    let draw_sun = |off: egui::Vec2, r: f32| {
        let sc = c + off * s;
        p.circle_filled(sc, r * s * 1.48, alpha(Color32::from_rgb(255, 196, 56), 0.16));
        p.circle_filled(sc, r * s * 1.22, alpha(Color32::from_rgb(255, 196, 56), 0.28));
        p.circle_filled(sc, r * s, Color32::from_rgb(255, 206, 74));
    };
    let draw_moon = |off: egui::Vec2, r: f32| {
        let mc = c + off * s;
        p.circle_filled(mc, r * s * 1.45, alpha(Color32::from_rgb(176, 204, 255), 0.14));
        draw_arc(
            p,
            mc,
            r * s * 0.78,
            0.14,
            0.88,
            Stroke::new((r * 0.34 * s).max(2.0), Color32::from_rgb(228, 236, 255)),
            20,
        );
        p.circle_filled(mc + vec2(11.0 * s, -8.0 * s), 1.8 * s, alpha(Color32::WHITE, 0.8));
        p.circle_filled(mc + vec2(-13.0 * s, -11.0 * s), 1.3 * s, alpha(Color32::WHITE, 0.65));
    };

    match code {
        0 => {
            if is_night {
                draw_moon(vec2(0.0, 0.0), 17.0);
            } else {
                draw_sun(vec2(0.0, 0.0), 16.0);
            }
        }
        1..=2 => {
            if is_night {
                draw_moon(vec2(-10.0, -10.0), 12.0);
            } else {
                draw_sun(vec2(-10.0, -10.0), 12.0);
            }
            draw_cloud(vec2(4.0, 6.0), 0.92, Color32::from_rgb(232, 238, 248));
        }
        3 | 45 | 48 => {
            draw_cloud(vec2(8.0, -4.0), 0.78, Color32::from_rgb(156, 170, 192));
            draw_cloud(vec2(-3.0, 6.0), 0.95, Color32::from_rgb(222, 229, 240));
        }
        51..=67 | 80..=82 => {
            draw_cloud(vec2(0.0, -6.0), 0.96, Color32::from_rgb(206, 218, 235));
            for x in [-12.0_f32, -2.0, 8.0] {
                p.line_segment(
                    [c + vec2(x * s, 12.0 * s), c + vec2((x - 4.0) * s, 24.0 * s)],
                    Stroke::new((3.0 * s).max(1.8), Color32::from_rgb(92, 188, 255)),
                );
            }
        }
        71..=77 | 85 | 86 => {
            draw_cloud(vec2(0.0, -6.0), 0.96, Color32::from_rgb(224, 234, 248));
            for (x, y) in [(-11.0_f32, 14.0_f32), (0.0, 21.0), (11.0, 14.0)] {
                p.circle_filled(c + vec2(x * s, y * s), (3.1 * s).max(2.0), Color32::from_rgb(220, 240, 255));
            }
        }
        _ => {
            draw_cloud(vec2(0.0, -7.0), 0.98, Color32::from_rgb(164, 178, 200));
            let bolt = vec![
                c + vec2(1.0 * s, 6.0 * s),
                c + vec2(-6.0 * s, 16.0 * s),
                c + vec2(0.0 * s, 16.0 * s),
                c + vec2(-3.0 * s, 26.0 * s),
                c + vec2(7.0 * s, 13.5 * s),
                c + vec2(1.0 * s, 13.5 * s),
            ];
            p.add(egui::Shape::convex_polygon(bolt, Color32::from_rgb(255, 214, 72), Stroke::NONE));
        }
    }
}

/// Capsule progress / range bar used for Weather high-low and Brightness/Volume levels.
pub fn draw_capsule_bar(p: &Painter, rect: Rect, fill_start: f32, fill_end: f32, start_col: Color32, end_col: Color32) {
    let rad = cr(rect.height() * 0.5);
    p.rect_filled(rect, rad, alpha(Color32::WHITE, 0.14));
    let a = fill_start.clamp(0.0, 1.0);
    let b = fill_end.clamp(a, 1.0);
    let seg = Rect::from_min_max(
        pos2(rect.left() + rect.width() * a, rect.top()),
        pos2(rect.left() + rect.width() * b, rect.bottom()),
    );
    if seg.width() >= 2.0 {
        let mut mesh = egui::Mesh::default();
        let steps = 8usize;
        for i in 0..=steps {
            let t = i as f32 / steps as f32;
            let x = seg.left() + seg.width() * t;
            let col = mix_color(start_col, end_col, t);
            mesh.colored_vertex(pos2(x, seg.top()), col);
            mesh.colored_vertex(pos2(x, seg.bottom()), col);
            if i < steps {
                let idx = (i * 2) as u32;
                mesh.add_triangle(idx, idx + 1, idx + 2);
                mesh.add_triangle(idx + 1, idx + 3, idx + 2);
            }
        }
        p.add(egui::Shape::mesh(mesh));
        let cap_r = (rect.height() * 0.48).min(seg.width() * 0.5);
        p.circle_filled(pos2(seg.left() + cap_r, seg.center().y), cap_r, start_col);
        p.circle_filled(pos2(seg.right() - cap_r, seg.center().y), cap_r, end_col);
    }
}
