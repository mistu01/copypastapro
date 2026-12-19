//! Compact edge-docked Neobrutalist floating pill bar.

use crate::clipboard;
use crate::database::{ClipboardItem, Database};
use crate::paste_helper::PasteHelper;
use crate::theme::{
    content_type_color, ACCENT_CORAL, ACCENT_CYAN, ACCENT_MINT, ACCENT_YELLOW, BG_ROOT,
    BG_SURFACE, BORDER_BLACK, TEXT_MUTED, TEXT_PRIMARY,
};
use crate::totp;
use egui::{CornerRadius, Margin, RichText, Stroke};

pub enum FloatingBarAction {
    None,
    Expand,
    Screenshot,
    MinimizeToTray,
    Pasted(String),
    ClearedTotp,
}

pub struct FloatingBar {
    pub visible: bool,
    items: Vec<ClipboardItem>,
}

impl FloatingBar {
    pub fn new(db: &Database) -> Self {
        let visible = db.get_bool_setting("floating_bar_enabled", true);
        let limit = db.get_i64_setting("floating_bar_entry_count", 5);
        let items = db.get_floating_bar_items(limit);
        Self { visible, items }
    }

    pub fn refresh(&mut self, db: &Database) {
        let limit = db.get_i64_setting("floating_bar_entry_count", 5);
        self.items = db.get_floating_bar_items(limit);
    }

    pub fn render(
        &mut self,
        ui: &mut egui::Ui,
        db: &Database,
        paste_helper: &PasteHelper,
    ) -> FloatingBarAction {
        let mut action = FloatingBarAction::None;

        egui::Frame::NONE
            .fill(BG_ROOT)
            .stroke(Stroke::new(2.5, BORDER_BLACK))
            .corner_radius(CornerRadius::same(14))
            .inner_margin(Margin::symmetric(10, 6))
            .shadow(egui::Shadow {
                offset: [4, 4],
                blur: 0,
                spread: 0,
                color: BORDER_BLACK,
            })
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;

                    // Drag handle + brand dot
                    let drag_resp = ui.add(
                        egui::Label::new(
                            RichText::new("⋮⋮").color(ACCENT_YELLOW).strong().size(14.0),
                        )
                        .sense(egui::Sense::drag()),
                    );
                    if drag_resp.drag_started() {
                        ui.ctx().send_viewport_cmd(egui::ViewportCommand::StartDrag);
                    }

                    // Active / Live 2FA chip
                    if let Some(active) = db.get_active_totp() {
                        if let Ok(code) =
                            totp::generate_code(&active.secret, active.digits, active.period)
                        {
                            let chip_resp = egui::Frame::NONE
                                .fill(ACCENT_MINT)
                                .stroke(Stroke::new(2.0, BORDER_BLACK))
                                .corner_radius(CornerRadius::same(7))
                                .inner_margin(Margin::symmetric(7, 3))
                                .show(ui, |ui| {
                                    ui.horizontal(|ui| {
                                        ui.spacing_mut().item_spacing.x = 4.0;
                                        ui.label(
                                            RichText::new(format!(
                                                "🔑 {} ({}s)",
                                                code.formatted_code, code.time_remaining
                                            ))
                                            .color(egui::Color32::BLACK)
                                            .strong()
                                            .size(11.5),
                                        );
                                        if ui
                                            .add(
                                                egui::Button::new(
                                                    RichText::new("×")
                                                        .color(egui::Color32::BLACK)
                                                        .strong()
                                                        .size(11.0),
                                                )
                                                .frame(false),
                                            )
                                            .on_hover_text("Dismiss live 2FA code")
                                            .clicked()
                                        {
                                            db.clear_active_totp();
                                            action = FloatingBarAction::ClearedTotp;
                                        }
                                    });
                                });
                            if ui
                                .interact(
                                    chip_resp.response.rect,
                                    egui::Id::new("pill_live_totp"),
                                    egui::Sense::click(),
                                )
                                .on_hover_text("Click to copy & paste 2FA code")
                                .clicked()
                            {
                                clipboard::set_clipboard_text(&code.raw_code, paste_helper);
                                if db.get_bool_setting("auto_paste_on_select", true) {
                                    paste_helper.restore_focus_and_paste(None);
                                }
                                action = FloatingBarAction::Pasted(format!(
                                    "Pasted 2FA: {}",
                                    code.formatted_code
                                ));
                            }
                            ui.ctx()
                                .request_repaint_after(std::time::Duration::from_millis(500));
                        }
                    }

                    // Clipboard item chips
                    let items_snapshot = self.items.clone();
                    for item in items_snapshot {
                        let (badge_bg, _badge_fg, type_tag) =
                            content_type_color(&item.content_type);
                        let label = if item.content_type == "image" {
                            if let Some(meta) = item.image_meta() {
                                format!("🖼 {}×{}", meta.width, meta.height)
                            } else {
                                "🖼 Image".to_string()
                            }
                        } else {
                            let one_line = item
                                .content
                                .replace(['\r', '\n', '\t'], " ")
                                .trim()
                                .to_string();
                            truncate_chars(&one_line, 18)
                        };

                        let border = if item.is_pill_pinned {
                            ACCENT_YELLOW
                        } else {
                            BORDER_BLACK
                        };

                        let btn_text = if item.is_pill_pinned {
                            format!("📌 {label}")
                        } else {
                            label
                        };

                        let btn = egui::Button::new(
                            RichText::new(btn_text)
                                .color(TEXT_PRIMARY)
                                .strong()
                                .size(11.5),
                        )
                        .fill(BG_SURFACE)
                        .stroke(Stroke::new(2.0, border))
                        .corner_radius(CornerRadius::same(7));

                        let resp = ui
                            .add(btn)
                            .on_hover_text(format!("[{type_tag}] Click to paste"));
                        if resp.clicked() {
                            if item.content_type == "image" {
                                if let Some(meta) = item.image_meta() {
                                    let ok = clipboard::copy_history_image(&meta, paste_helper);
                                    if ok {
                                        db.touch_item(item.id);
                                        if db.get_bool_setting("auto_paste_on_select", true) {
                                            paste_helper.restore_focus_and_paste(None);
                                        }
                                        action = FloatingBarAction::Pasted(
                                            "Pasted image from pill bar".to_string(),
                                        );
                                    }
                                }
                            } else {
                                clipboard::set_clipboard_text(&item.content, paste_helper);
                                db.touch_item(item.id);
                                if db.get_bool_setting("auto_paste_on_select", true) {
                                    paste_helper.restore_focus_and_paste(None);
                                }
                                action = FloatingBarAction::Pasted(format!(
                                    "Pasted: {}",
                                    truncate_chars(item.content.trim(), 24)
                                ));
                            }
                        }
                        let _ = badge_bg;
                    }

                    if self.items.is_empty() {
                        ui.label(
                            RichText::new("Copy anything to get started")
                                .color(TEXT_MUTED)
                                .size(11.5),
                        );
                    }

                    ui.separator();

                    // Screenshot button
                    if ui
                        .add(
                            egui::Button::new(
                                RichText::new("📸").color(egui::Color32::BLACK).size(12.0),
                            )
                            .fill(ACCENT_CYAN)
                            .stroke(Stroke::new(2.0, BORDER_BLACK))
                            .corner_radius(CornerRadius::same(6)),
                        )
                        .on_hover_text("Take Screenshot (PrtScn)")
                        .clicked()
                    {
                        action = FloatingBarAction::Screenshot;
                    }

                    // Expand button
                    if ui
                        .add(
                            egui::Button::new(
                                RichText::new("⊞").color(egui::Color32::BLACK).strong().size(12.5),
                            )
                            .fill(ACCENT_YELLOW)
                            .stroke(Stroke::new(2.0, BORDER_BLACK))
                            .corner_radius(CornerRadius::same(6)),
                        )
                        .on_hover_text("Open Clipboard Manager (Win+V)")
                        .clicked()
                    {
                        action = FloatingBarAction::Expand;
                    }

                    // Minimize to tray button
                    if ui
                        .add(
                            egui::Button::new(
                                RichText::new("—").color(TEXT_PRIMARY).strong().size(12.0),
                            )
                            .fill(BG_SURFACE)
                            .stroke(Stroke::new(2.0, ACCENT_CORAL))
                            .corner_radius(CornerRadius::same(6)),
                        )
                        .on_hover_text("Minimize to System Tray")
                        .clicked()
                    {
                        action = FloatingBarAction::MinimizeToTray;
                    }
                });
            });

        action
    }
}

fn truncate_chars(s: &str, max_chars: usize) -> String {
    let mut chars = s.chars();
    let collected: String = chars.by_ref().take(max_chars).collect();
    if chars.next().is_some() {
        format!("{collected}…")
    } else {
        collected
    }
}
