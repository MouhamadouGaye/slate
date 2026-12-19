use eframe::egui::{self, epaint::Shadow, vec2, Color32, Rounding, Stroke};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Plain = 0,
    Comment,
    Str,
    Number,
    Keyword,
    Func,
    Type,
    Const,
    Param,
    Tag,
    Attr,
    Punct,
}

#[derive(Clone)]
pub struct Theme {
    pub name: &'static str,
    pub bg: Color32,
    pub panel: Color32,
    pub panel2: Color32,
    pub border: Color32,
    pub text: Color32,
    pub muted: Color32,
    pub accent: Color32,
    pub ok: Color32,
    pub danger: Color32,
    pub warn: Color32,
    pub info: Color32,
    pub line_hl: Color32,
    pub syn: [Color32; 12], // dans l'ordre de `Kind`
}

impl Theme {
    pub fn color(&self, k: Kind) -> Color32 {
        self.syn[k as usize]
    }
    pub fn sel(&self) -> Color32 {
        let a = self.accent;
        Color32::from_rgba_unmultiplied(a.r(), a.g(), a.b(), 70)
    }
}

const fn c(h: u32) -> Color32 {
    Color32::from_rgb((h >> 16) as u8, (h >> 8) as u8, h as u8)
}

pub fn all() -> Vec<Theme> {
    vec![
        Theme {
            name: "Slate",
            bg: c(0x0f1420),
            panel: c(0x151b28),
            panel2: c(0x1b2333),
            border: c(0x263044),
            text: c(0xe2e8f0),
            muted: c(0x8492a8),
            accent: c(0x5eead4),
            ok: c(0x4ade80),
            danger: c(0xf87171),
            warn: c(0xfbbf24),
            info: c(0x60a5fa),
            line_hl: c(0x131a29),
            //     plain     comment    str        number     keyword    func       type       const      param      tag        attr       punct
            syn: [
                c(0xe2e8f0),
                c(0x64748b),
                c(0x86efac),
                c(0xfdba74),
                c(0x7dd3fc),
                c(0x5eead4),
                c(0xfcd34d),
                c(0xf9a8d4),
                c(0xfda4af),
                c(0x7dd3fc),
                c(0xc4b5fd),
                c(0x94a3b8),
            ],
        },
        Theme {
            name: "Midnight",
            bg: c(0x0b1020),
            panel: c(0x111833),
            panel2: c(0x171f40),
            border: c(0x252f5c),
            text: c(0xdbe4ff),
            muted: c(0x8590b8),
            accent: c(0xa78bfa),
            ok: c(0x6ee7b7),
            danger: c(0xfb7185),
            warn: c(0xfcd34d),
            info: c(0x93c5fd),
            line_hl: c(0x101733),
            syn: [
                c(0xdbe4ff),
                c(0x5f6b99),
                c(0x7ee7c0),
                c(0xff9e80),
                c(0xc4b5fd),
                c(0x82aaff),
                c(0xffd479),
                c(0xf78fb3),
                c(0xf7b7a3),
                c(0xc4b5fd),
                c(0x82aaff),
                c(0x8b97c7),
            ],
        },
        Theme {
            name: "Obsidian",
            bg: c(0x0b0b0d),
            panel: c(0x131316),
            panel2: c(0x1a1a1f),
            border: c(0x2a2a31),
            text: c(0xe8e6e3),
            muted: c(0x8b8a91),
            accent: c(0xfbbf24),
            ok: c(0xa3e635),
            danger: c(0xef4444),
            warn: c(0xfb923c),
            info: c(0x7dd3fc),
            line_hl: c(0x121215),
            syn: [
                c(0xe8e6e3),
                c(0x6b6b73),
                c(0xa3e635),
                c(0xfde68a),
                c(0xfb923c),
                c(0xfbbf24),
                c(0x67e8f9),
                c(0xf472b6),
                c(0xfca5a5),
                c(0xfb923c),
                c(0xfbbf24),
                c(0xa8a29e),
            ],
        },
        Theme {
            name: "Aurora",
            bg: c(0x08120f),
            panel: c(0x0e1c18),
            panel2: c(0x13261f),
            border: c(0x1f3a31),
            text: c(0xd8f3e8),
            muted: c(0x7fa597),
            accent: c(0x34d399),
            ok: c(0x4ade80),
            danger: c(0xfb7185),
            warn: c(0xfacc15),
            info: c(0x22d3ee),
            line_hl: c(0x0c1915),
            syn: [
                c(0xd8f3e8),
                c(0x5b8272),
                c(0x86efac),
                c(0xfcd34d),
                c(0xf0abfc),
                c(0x67e8f9),
                c(0xa5b4fd),
                c(0xf9a8d4),
                c(0xfdba74),
                c(0xf0abfc),
                c(0x67e8f9),
                c(0x8fb8a9),
            ],
        },
    ]
}

pub fn apply(ctx: &egui::Context, t: &Theme) {
    let mut v = egui::Visuals::dark();
    v.panel_fill = t.panel;
    v.window_fill = t.panel;
    v.extreme_bg_color = t.bg;
    v.faint_bg_color = t.panel2;
    v.override_text_color = Some(t.text);
    v.hyperlink_color = t.accent;
    v.selection.bg_fill = t.sel();
    v.selection.stroke = Stroke::new(1.0_f32, t.accent);
    v.window_stroke = Stroke::new(1.0_f32, t.border);
    v.window_rounding = Rounding::same(10.0);
    v.menu_rounding = Rounding::same(8.0);
    // ombres portées des fenêtres, menus et popups
    v.window_shadow = Shadow {
        offset: vec2(0.0, 12.0),
        blur: 32.0,
        spread: 0.0,
        color: Color32::from_black_alpha(150),
    };
    v.popup_shadow = Shadow {
        offset: vec2(0.0, 8.0),
        blur: 20.0,
        spread: 0.0,
        color: Color32::from_black_alpha(140),
    };
    for w in [
        &mut v.widgets.noninteractive,
        &mut v.widgets.inactive,
        &mut v.widgets.hovered,
        &mut v.widgets.active,
        &mut v.widgets.open,
    ] {
        w.rounding = Rounding::same(6.0);
    }
    v.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, t.border);
    v.widgets.inactive.weak_bg_fill = t.panel2;
    v.widgets.inactive.bg_fill = t.panel2;
    v.widgets.hovered.weak_bg_fill = t.border;
    v.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, t.accent);
    v.widgets.active.weak_bg_fill = t.border;
    ctx.set_visuals(v);
    let mut s = (*ctx.style()).clone();
    s.spacing.item_spacing = vec2(8.0, 6.0);
    s.spacing.button_padding = vec2(10.0, 4.0);
    s.spacing.menu_margin = egui::Margin::same(8.0);
    ctx.set_style(s);
}
