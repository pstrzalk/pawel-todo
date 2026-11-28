//! Calm dark theme, large hyperlegible font, pastel per-space accents.

use egui::{Color32, FontData, FontDefinitions, FontFamily, FontId, Stroke, TextStyle};
use std::sync::Arc;

pub const BG: Color32 = Color32::from_rgb(0x1b, 0x1c, 0x20);
pub const CARD: Color32 = Color32::from_rgb(0x25, 0x27, 0x2d);
pub const INPUT_BG: Color32 = Color32::from_rgb(0x15, 0x16, 0x1a);
pub const TEXT: Color32 = Color32::from_rgb(0xd9, 0xd6, 0xcf);
pub const TEXT_DIM: Color32 = Color32::from_rgb(0x8f, 0x8c, 0x86);
/// Archived cards whose space no longer exists.
pub const GONE: Color32 = Color32::from_rgb(0x8a, 0x8a, 0x8a);
pub const BORDER: Color32 = Color32::from_rgb(0x33, 0x35, 0x3c);

/// (name, colour) — soft pastels that stay readable on the dark background.
pub const ACCENTS: [(&str, Color32); 8] = [
    ("szałwia", Color32::from_rgb(0x9f, 0xc0, 0x9a)),
    ("lawenda", Color32::from_rgb(0xb4, 0xa7, 0xd6)),
    ("brzoskwinia", Color32::from_rgb(0xe0, 0xb3, 0x94)),
    ("błękit", Color32::from_rgb(0x8f, 0xb8, 0xd8)),
    ("róż", Color32::from_rgb(0xd9, 0xa0, 0xb0)),
    ("piasek", Color32::from_rgb(0xd4, 0xc4, 0x8f)),
    ("morski", Color32::from_rgb(0x8c, 0xc5, 0xbd)),
    ("glicynia", Color32::from_rgb(0xc9, 0xa8, 0xd0)),
];

pub fn accent(i: usize) -> Color32 {
    ACCENTS[i % ACCENTS.len()].1
}

/// Linear blend a→b by t.
pub fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let l = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color32::from_rgb(l(a.r(), b.r()), l(a.g(), b.g()), l(a.b(), b.b()))
}

pub const BOLD: &str = "bold";

pub fn bold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(BOLD.into()))
}

pub fn install(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();
    fonts.font_data.insert(
        "atkinson".into(),
        Arc::new(FontData::from_static(include_bytes!(
            "../assets/fonts/AtkinsonHyperlegible-Regular.ttf"
        ))),
    );
    fonts.font_data.insert(
        "atkinson-bold".into(),
        Arc::new(FontData::from_static(include_bytes!(
            "../assets/fonts/AtkinsonHyperlegible-Bold.ttf"
        ))),
    );
    // Shortcut symbols (⌘ ⌥ ⇧ ↵ arrows) come from a macOS system font, loaded at runtime.
    let symbols = std::fs::read("/System/Library/Fonts/Supplemental/Arial Unicode.ttf")
        .ok()
        .map(|bytes| {
            fonts
                .font_data
                .insert("symbols".into(), Arc::new(FontData::from_owned(bytes)));
            "symbols".to_string()
        });
    // Our font first; egui's defaults stay as fallback for missing glyphs (emoji).
    let mut fallback = fonts.families[&FontFamily::Proportional].clone();
    if let Some(sym) = &symbols {
        fallback.insert(0, sym.clone());
    }
    let mut prop = vec!["atkinson".to_string()];
    prop.extend(fallback.clone());
    fonts.families.insert(FontFamily::Proportional, prop);
    let mut b = vec!["atkinson-bold".to_string()];
    b.extend(fallback);
    fonts.families.insert(FontFamily::Name(BOLD.into()), b);
    ctx.set_fonts(fonts);

    ctx.style_mut(|s| {
        use FontFamily::*;
        s.text_styles = [
            (TextStyle::Heading, FontId::new(32.0, Proportional)),
            (TextStyle::Body, FontId::new(23.0, Proportional)),
            (TextStyle::Button, FontId::new(21.0, Proportional)),
            (TextStyle::Small, FontId::new(18.0, Proportional)),
            (TextStyle::Monospace, FontId::new(21.0, Monospace)),
        ]
        .into();
        s.spacing.item_spacing = egui::vec2(12.0, 12.0);
        s.spacing.button_padding = egui::vec2(14.0, 8.0);
        s.spacing.scroll.bar_width = 8.0;

        let v = &mut s.visuals;
        *v = egui::Visuals::dark();
        v.override_text_color = Some(TEXT);
        v.panel_fill = BG;
        v.window_fill = mix(BG, CARD, 0.6);
        v.window_stroke = Stroke::new(1.0_f32, BORDER);
        v.extreme_bg_color = INPUT_BG;
        v.faint_bg_color = CARD;
        v.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, BORDER);
        v.window_shadow = egui::epaint::Shadow::NONE;
        v.popup_shadow = egui::epaint::Shadow::NONE;
    });
}

/// Per-frame accent colours (text cursor, selection) follow the current space.
pub fn apply_accent(ctx: &egui::Context, a: Color32) {
    ctx.style_mut(|s| {
        s.visuals.selection.bg_fill = mix(BG, a, 0.35);
        s.visuals.selection.stroke = Stroke::new(1.5_f32, a);
        s.visuals.text_cursor.stroke = Stroke::new(2.5_f32, a);
        s.visuals.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, mix(BORDER, a, 0.5));
    });
}
