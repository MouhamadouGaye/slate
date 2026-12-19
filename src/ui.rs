// use eframe::egui::{self, vec2, Color32, Rect, Sense, Stroke};

// pub const BG: Color32 = Color32::from_rgb(0x0f, 0x14, 0x20);
// pub const PANEL: Color32 = Color32::from_rgb(0x15, 0x1b, 0x28);
// pub const PANEL2: Color32 = Color32::from_rgb(0x1b, 0x23, 0x33);
// pub const BORDER: Color32 = Color32::from_rgb(0x26, 0x30, 0x44);
// pub const TEXT: Color32 = Color32::from_rgb(0xe2, 0xe8, 0xf0);
// pub const MUTED: Color32 = Color32::from_rgb(0x84, 0x92, 0xa8);
// pub const ACCENT: Color32 = Color32::from_rgb(0x5e, 0xea, 0xd4);
// pub const OK: Color32 = Color32::from_rgb(0x4a, 0xde, 0x80);
// pub const DANGER: Color32 = Color32::from_rgb(0xf8, 0x71, 0x71);

// pub fn apply_theme(ctx: &egui::Context) {
//     let mut v = egui::Visuals::dark();
//     v.panel_fill = PANEL;
//     v.window_fill = PANEL;
//     v.extreme_bg_color = BG;
//     v.override_text_color = Some(TEXT);
//     v.selection.bg_fill = Color32::from_rgba_unmultiplied(0x5e, 0xea, 0xd4, 60);
//     v.selection.stroke = Stroke::new(1.0_f32, ACCENT);
//     v.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, BORDER);
//     v.widgets.inactive.weak_bg_fill = PANEL2;
//     v.widgets.hovered.weak_bg_fill = BORDER;
//     v.window_stroke = Stroke::new(1.0_f32, BORDER);
//     ctx.set_visuals(v);
//     let mut style = (*ctx.style()).clone();
//     style.spacing.item_spacing = vec2(8.0, 6.0);
//     ctx.set_style(style);
// }

// /// Logo Slate dessiné au painter (même géométrie que assets/logo.svg).
// pub fn logo(ui: &mut egui::Ui, size: f32) {
//     let (rect, _) = ui.allocate_exact_size(vec2(size, size), Sense::hover());
//     let p = ui.painter();
//     let s = size / 160.0;
//     let pt = |x: f32, y: f32| rect.min + vec2(x * s, y * s);
//     p.rect_filled(rect, 36.0 * s, Color32::from_rgb(0x27, 0x31, 0x45));
//     let seg = |a: (f32, f32), b: (f32, f32), c: Color32| {
//         p.line_segment([pt(a.0, a.1), pt(b.0, b.1)], Stroke::new(10.0 * s, c));
//     };
//     seg((38.0, 52.0), (122.0, 52.0), Color32::from_rgba_unmultiplied(0x64, 0x74, 0x8b, 140));
//     seg((38.0, 80.0), (96.0, 80.0), Color32::from_rgba_unmultiplied(0x94, 0xa3, 0xb8, 190));
//     seg((38.0, 108.0), (74.0, 108.0), ACCENT);
//     // curseur horizontal
//     let cur = Rect::from_min_size(pt(88.0, 103.0), vec2(34.0 * s, 10.0 * s));
//     p.rect_filled(cur, 3.0 * s, Color32::from_rgb(0xe2, 0xf8, 0xff));
// }

// pub fn ago(ts: u64) -> String {
//     let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(ts);
//     let d = now.saturating_sub(ts);
//     match d {
//         0..=59 => "à l'instant".into(),
//         60..=3599 => format!("il y a {} min", d / 60),
//         3600..=86399 => format!("il y a {} h", d / 3600),
//         _ => format!("il y a {} j", d / 86400),
//     }
// }
use crate::theme::Theme;
use eframe::egui::{self, pos2, vec2, Color32, Rect, Sense, Stroke};

/// Logo Slate dessiné au painter (même géométrie que assets/logo.svg).
pub fn logo(ui: &mut egui::Ui, size: f32, t: &Theme) {
    let (rect, _) = ui.allocate_exact_size(vec2(size, size), Sense::hover());
    let p = ui.painter();
    let s = size / 160.0;
    let pt = |x: f32, y: f32| rect.min + vec2(x * s, y * s);
    p.rect_filled(rect, 36.0 * s, t.panel2);
    p.rect_stroke(rect, 36.0 * s, Stroke::new(1.0_f32, t.border));
    let seg = |a: (f32, f32), b: (f32, f32), c: Color32| {
        p.line_segment([pt(a.0, a.1), pt(b.0, b.1)], Stroke::new(10.0 * s, c))
    };
    seg(
        (38.0, 52.0),
        (122.0, 52.0),
        Color32::from_rgba_unmultiplied(0x64, 0x74, 0x8b, 140),
    );
    seg(
        (38.0, 80.0),
        (96.0, 80.0),
        Color32::from_rgba_unmultiplied(0x94, 0xa3, 0xb8, 190),
    );
    seg((38.0, 108.0), (74.0, 108.0), t.accent);
    p.rect_filled(
        Rect::from_min_size(pt(88.0, 103.0), vec2(34.0 * s, 10.0 * s)),
        3.0 * s,
        Color32::from_rgb(0xe2, 0xf8, 0xff),
    );
}

pub fn ago(ts: u64) -> String {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(ts);
    let d = now.saturating_sub(ts);
    match d {
        0..=59 => "à l'instant".into(),
        60..=3599 => format!("il y a {} min", d / 60),
        3600..=86399 => format!("il y a {} h", d / 3600),
        _ => format!("il y a {} j", d / 86400),
    }
}

fn quad(p: &egui::Painter, pts: [egui::Pos2; 4], cols: [Color32; 4]) {
    let mut m = egui::Mesh::default();
    for i in 0..4 {
        m.colored_vertex(pts[i], cols[i]);
    }
    m.add_triangle(0, 1, 2);
    m.add_triangle(0, 2, 3);
    p.add(egui::Shape::mesh(m));
}

/// Ombre douce qui tombe sous le bord bas de `r`.
pub fn shadow_below(p: &egui::Painter, r: Rect, h: f32, alpha: u8) {
    let (a, z) = (Color32::from_black_alpha(alpha), Color32::TRANSPARENT);
    quad(
        p,
        [
            pos2(r.left(), r.bottom()),
            pos2(r.right(), r.bottom()),
            pos2(r.right(), r.bottom() + h),
            pos2(r.left(), r.bottom() + h),
        ],
        [a, a, z, z],
    );
}
/// Ombre qui part du bord droit de `r`.
pub fn shadow_right(p: &egui::Painter, r: Rect, w: f32, alpha: u8) {
    let (a, z) = (Color32::from_black_alpha(alpha), Color32::TRANSPARENT);
    quad(
        p,
        [
            pos2(r.right(), r.top()),
            pos2(r.right() + w, r.top()),
            pos2(r.right() + w, r.bottom()),
            pos2(r.right(), r.bottom()),
        ],
        [a, z, z, a],
    );
}
/// Ombre qui remonte depuis le bord haut de `r`.
pub fn shadow_above(p: &egui::Painter, r: Rect, h: f32, alpha: u8) {
    let (a, z) = (Color32::from_black_alpha(alpha), Color32::TRANSPARENT);
    quad(
        p,
        [
            pos2(r.left(), r.top() - h),
            pos2(r.right(), r.top() - h),
            pos2(r.right(), r.top()),
            pos2(r.left(), r.top()),
        ],
        [z, z, a, a],
    );
}
