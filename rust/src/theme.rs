//! Neobrutalist Dark Design System matching `app/styles.py`.

use egui::{Color32, CornerRadius, FontData, FontDefinitions, FontFamily, Stroke, Style, Visuals};
use std::sync::Arc;

pub const BG_ROOT: Color32 = Color32::from_rgb(0x12, 0x13, 0x16);
pub const BG_SURFACE: Color32 = Color32::from_rgb(0x18, 0x19, 0x1F);
pub const BG_SURFACE_HOVER: Color32 = Color32::from_rgb(0x22, 0x25, 0x2E);
pub const BG_TAB_BAR: Color32 = Color32::from_rgb(0x16, 0x17, 0x1D);
pub const BORDER_BLACK: Color32 = Color32::from_rgb(0x00, 0x00, 0x00);

pub const TEXT_PRIMARY: Color32 = Color32::from_rgb(0xF8, 0xFA, 0xFC);
pub const TEXT_MUTED: Color32 = Color32::from_rgb(0x94, 0xA3, 0xB8);

pub const ACCENT_YELLOW: Color32 = Color32::from_rgb(0xFF, 0xE6, 0x00);
pub const ACCENT_MINT: Color32 = Color32::from_rgb(0x00, 0xF5, 0x9B);
pub const ACCENT_CYAN: Color32 = Color32::from_rgb(0x38, 0xBD, 0xF8);
pub const ACCENT_CORAL: Color32 = Color32::from_rgb(0xFF, 0x47, 0x57);
pub const ACCENT_PURPLE: Color32 = Color32::from_rgb(0xC0, 0x84, 0xFC);

/// Load Windows Segoe UI (if present) for crisp native typography.
fn install_windows_fonts(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();

    let candidates = [
        ("segoe_ui", "C:\\Windows\\Fonts\\segoeui.ttf"),
        ("segoe_ui_sym", "C:\\Windows\\Fonts\\seguisym.ttf"),
    ];

    for (name, path) in candidates {
        if let Ok(bytes) = std::fs::read(path) {
            fonts
                .font_data
                .insert(name.to_owned(), Arc::new(FontData::from_owned(bytes)));
            if let Some(fam) = fonts.families.get_mut(&FontFamily::Proportional) {
                if name == "segoe_ui" {
                    fam.insert(0, name.to_owned());
                } else {
                    fam.push(name.to_owned());
                }
            }
        }
    }

    ctx.set_fonts(fonts);
}

pub fn apply_neobrutalist_style(ctx: &egui::Context) {
    install_windows_fonts(ctx);

    let mut style = Style::default();
    let mut visuals = Visuals::dark();

    visuals.window_fill = BG_ROOT;
    visuals.panel_fill = BG_ROOT;
    visuals.extreme_bg_color = BG_SURFACE;
    visuals.override_text_color = Some(TEXT_PRIMARY);
    visuals.selection.bg_fill = ACCENT_YELLOW;
    visuals.selection.stroke = Stroke::new(1.0_f32, Color32::BLACK);

    visuals.window_corner_radius = CornerRadius::same(12);
    visuals.window_stroke = Stroke::new(2.5_f32, BORDER_BLACK);

    visuals.widgets.noninteractive.bg_fill = BG_SURFACE;
    visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, TEXT_PRIMARY);
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.5_f32, BORDER_BLACK);
    visuals.widgets.noninteractive.corner_radius = CornerRadius::same(8);

    visuals.widgets.inactive.bg_fill = BG_SURFACE;
    visuals.widgets.inactive.weak_bg_fill = BG_SURFACE;
    visuals.widgets.inactive.fg_stroke = Stroke::new(1.5_f32, TEXT_PRIMARY);
    visuals.widgets.inactive.bg_stroke = Stroke::new(2.0_f32, BORDER_BLACK);
    visuals.widgets.inactive.corner_radius = CornerRadius::same(8);

    visuals.widgets.hovered.bg_fill = BG_SURFACE_HOVER;
    visuals.widgets.hovered.weak_bg_fill = BG_SURFACE_HOVER;
    visuals.widgets.hovered.fg_stroke = Stroke::new(1.5_f32, Color32::WHITE);
    visuals.widgets.hovered.bg_stroke = Stroke::new(2.0_f32, ACCENT_YELLOW);
    visuals.widgets.hovered.corner_radius = CornerRadius::same(8);

    visuals.widgets.active.bg_fill = ACCENT_YELLOW;
    visuals.widgets.active.weak_bg_fill = ACCENT_YELLOW;
    visuals.widgets.active.fg_stroke = Stroke::new(2.0_f32, Color32::BLACK);
    visuals.widgets.active.bg_stroke = Stroke::new(2.0_f32, BORDER_BLACK);
    visuals.widgets.active.corner_radius = CornerRadius::same(8);

    style.visuals = visuals;
    style.spacing.item_spacing = egui::vec2(8.0, 6.0);
    style.spacing.button_padding = egui::vec2(10.0, 5.0);
    ctx.set_style(style);
}

/// Draw a small colored Neobrutalist pill badge.
pub fn badge(ui: &mut egui::Ui, label: &str, bg: Color32, fg: Color32) {
    let frame = egui::Frame::NONE
        .fill(bg)
        .stroke(Stroke::new(1.5_f32, BORDER_BLACK))
        .corner_radius(CornerRadius::same(4))
        .inner_margin(egui::Margin::symmetric(5, 1));
    frame.show(ui, |ui| {
        ui.label(egui::RichText::new(label).size(10.0).strong().color(fg));
    });
}

/// Accent color for a clipboard item's `content_type`.
pub fn content_type_color(content_type: &str) -> (Color32, Color32, &'static str) {
    match content_type {
        "url" => (ACCENT_CYAN, Color32::BLACK, "URL"),
        "email" => (ACCENT_PURPLE, Color32::BLACK, "MAIL"),
        "color" => (ACCENT_YELLOW, Color32::BLACK, "HEX"),
        "code" => (ACCENT_MINT, Color32::BLACK, "CODE"),
        "image" => (ACCENT_CORAL, Color32::WHITE, "IMG"),
        _ => (Color32::from_rgb(0x33, 0x41, 0x55), TEXT_PRIMARY, "TXT"),
    }
}
