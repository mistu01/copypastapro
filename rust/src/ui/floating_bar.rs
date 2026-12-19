//! Compact edge-docked Neobrutalist floating pill bar with collapse/expand mode,
//! auto-sizing, crisp vector icons, and reliable window dragging.

use crate::clipboard;
use crate::database::{ClipboardItem, Database};
use crate::icons;
use crate::paste_helper::PasteHelper;
use crate::theme::{
    content_type_color, ACCENT_CORAL, ACCENT_CYAN, ACCENT_MINT, ACCENT_YELLOW, BG_ROOT,
    BG_SURFACE, BORDER_BLACK, TEXT_MUTED, TEXT_PRIMARY,
};
use crate::totp;
use egui::{vec2, CornerRadius, Margin, RichText, Stroke};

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
    pub collapsed: bool,
    items: Vec<ClipboardItem>,
    last_sent_size: egui::Vec2,
}

impl FloatingBar {
    pub fn new(db: &Database) -> Self {
        let visible = db.get_bool_setting("floating_bar_enabled", true);
        let collapsed = db.get_bool_setting("floating_bar_collapsed", false);
        let limit = db.get_i64_setting("floating_bar_entry_count", 5);
        let items = db.get_floating_bar_items(limit);
        Self {
            visible,
            collapsed,
            items,
            last_sent_size: vec2(0.0, 0.0),
        }
    }

    pub fn refresh(&mut self, db: &Database) {
        let limit = db.get_i64_setting("floating_bar_entry_count", 5);
        self.items = db.get_floating_bar_items(limit);
    }

    pub fn current_size(&self) -> egui::Vec2 {
        if self.last_sent_size.x > 10.0 && self.last_sent_size.y > 10.0 {
            self.last_sent_size
        } else if self.collapsed {
            vec2(200.0, 50.0)
        } else {
            vec2(520.0, 50.0)
        }
    }

    pub fn render(
        &mut self,
        ui: &mut egui::Ui,
        db: &Database,
        paste_helper: &PasteHelper,
    ) -> FloatingBarAction {
        let mut action = FloatingBarAction::None;

        let content_rect = egui::Frame::NONE
            .fill(BG_ROOT)
            .stroke(Stroke::new(2.5_f32, BORDER_BLACK))
            .corner_radius(CornerRadius::same(12))
            .inner_margin(Margin::symmetric(9, 6))
            .show(ui, |ui| {
                ui.set_height(32.0);
                let row = ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;

                    // Visible 6-dot drag grip
                    let grip = icons::grip_widget(ui, 22.0, 28.0, ACCENT_YELLOW);
                    if grip.drag_started_by(egui::PointerButton::Primary) {
                        ui.ctx().send_viewport_cmd(egui::ViewportCommand::StartDrag);
                    }

                    // Active / Live 2FA chip (shown in both collapsed and expanded states)
                    if let Some(active) = db.get_active_totp() {
                        if let Ok(code) =
                            totp::generate_code(&active.secret, active.digits, active.period)
                        {
                            egui::Frame::NONE
                                .fill(ACCENT_MINT)
                                .stroke(Stroke::new(2.0_f32, BORDER_BLACK))
                                .corner_radius(CornerRadius::same(7))
                                .inner_margin(Margin::symmetric(7, 3))
                                .show(ui, |ui| {
                                    ui.horizontal(|ui| {
                                        ui.spacing_mut().item_spacing.x = 4.0;

                                        // Separate clickable copy/paste area so it NEVER steals clicks from the X button!
                                        let code_btn = ui
                                            .horizontal(|ui| {
                                                ui.spacing_mut().item_spacing.x = 4.0;
                                                icons::inline_icon(ui, 13.0, |p, r| {
                                                    icons::draw_key(p, r, egui::Color32::BLACK);
                                                });
                                                ui.add(
                                                    egui::Label::new(
                                                        RichText::new(format!(
                                                            "{} ({}s)",
                                                            code.formatted_code,
                                                            code.time_remaining
                                                        ))
                                                        .color(egui::Color32::BLACK)
                                                        .strong()
                                                        .size(11.5),
                                                    )
                                                    .sense(egui::Sense::click()),
                                                )
                                            })
                                            .inner
                                            .on_hover_cursor(egui::CursorIcon::PointingHand)
                                            .on_hover_text("Click to copy & paste 2FA code");

                                        if code_btn.clicked() {
                                            clipboard::set_clipboard_text(
                                                &code.raw_code,
                                                paste_helper,
                                            );
                                            if db.get_bool_setting("auto_paste_on_select", true) {
                                                paste_helper.restore_focus_and_paste(None);
                                            }
                                            action = FloatingBarAction::Pasted(format!(
                                                "Pasted 2FA: {}",
                                                code.formatted_code
                                            ));
                                        }

                                        let close_r = icons::small_icon_button(
                                            ui,
                                            16.0,
                                            "Dismiss live 2FA",
                                            |p, r| {
                                                icons::draw_close(p, r, egui::Color32::BLACK);
                                            },
                                        );
                                        if close_r.clicked() {
                                            db.clear_active_totp();
                                            action = FloatingBarAction::ClearedTotp;
                                        }
                                    });
                                });

                            ui.ctx()
                                .request_repaint_after(std::time::Duration::from_millis(500));
                        }
                    }

                    // Clipboard item chips (hidden when collapsed!)
                    if !self.collapsed {
                        let items_snapshot = self.items.clone();
                        for item in items_snapshot {
                            let (_, _, type_tag) = content_type_color(&item.content_type);
                            let is_image = item.content_type == "image";
                            let label = if is_image {
                                if let Some(meta) = item.image_meta() {
                                    format!("{}x{}", meta.width, meta.height)
                                } else {
                                    "Image".to_string()
                                }
                            } else {
                                let one_line = item
                                    .content
                                    .replace(['\r', '\n', '\t'], " ")
                                    .trim()
                                    .to_string();
                                truncate_chars(&one_line, 16)
                            };

                            let border = if item.is_pill_pinned {
                                ACCENT_YELLOW
                            } else {
                                BORDER_BLACK
                            };

                            let chip_out = egui::Frame::NONE
                                .fill(BG_SURFACE)
                                .stroke(Stroke::new(2.0_f32, border))
                                .corner_radius(CornerRadius::same(7))
                                .inner_margin(Margin::symmetric(8, 4))
                                .show(ui, |ui| {
                                    ui.horizontal(|ui| {
                                        ui.spacing_mut().item_spacing.x = 4.0;
                                        if item.is_pill_pinned {
                                            icons::inline_icon(ui, 12.0, |p, r| {
                                                icons::draw_pin(p, r, ACCENT_YELLOW, true);
                                            });
                                        }
                                        if is_image {
                                            icons::inline_icon(ui, 13.0, |p, r| {
                                                icons::draw_image(p, r, ACCENT_CORAL);
                                            });
                                        }
                                        ui.label(
                                            RichText::new(&label)
                                                .color(TEXT_PRIMARY)
                                                .strong()
                                                .size(11.5),
                                        );
                                    });
                                });

                            let chip_resp = ui
                                .interact(
                                    chip_out.response.rect,
                                    egui::Id::new(("pill_chip", item.id)),
                                    egui::Sense::click(),
                                )
                                .on_hover_text(format!("[{type_tag}] Click to paste"));

                            if chip_resp.hovered() {
                                ui.painter().rect_stroke(
                                    chip_out.response.rect,
                                    CornerRadius::same(7),
                                    Stroke::new(2.0_f32, ACCENT_CYAN),
                                    egui::StrokeKind::Inside,
                                );
                            }

                            if chip_resp.clicked() {
                                if is_image {
                                    if let Some(meta) = item.image_meta() {
                                        if clipboard::copy_history_image(&meta, paste_helper) {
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
                        }

                        if self.items.is_empty() {
                            ui.label(
                                RichText::new("Copy anything to get started")
                                    .color(TEXT_MUTED)
                                    .size(11.5),
                            );
                        }
                    }

                    // Thin vertical divider
                    let (div_r, _) = ui.allocate_exact_size(vec2(2.0, 22.0), egui::Sense::hover());
                    ui.painter()
                        .rect_filled(div_r, CornerRadius::same(1), BORDER_BLACK);

                    // Collapse / Expand pill bar button
                    let is_collapsed = self.collapsed;
                    if icons::icon_button(
                        ui,
                        28.0,
                        BG_SURFACE,
                        ACCENT_YELLOW,
                        if is_collapsed {
                            "Expand Pill Bar"
                        } else {
                            "Compact Pill Bar"
                        },
                        |p, r| {
                            if is_collapsed {
                                icons::draw_chevron_right(p, r, ACCENT_YELLOW);
                            } else {
                                icons::draw_chevron_left(p, r, ACCENT_YELLOW);
                            }
                        },
                    )
                    .clicked()
                    {
                        self.collapsed = !self.collapsed;
                        db.set_bool_setting("floating_bar_collapsed", self.collapsed);
                    }

                    // Screenshot button
                    if icons::icon_button(
                        ui,
                        28.0,
                        ACCENT_CYAN,
                        BORDER_BLACK,
                        "Take Screenshot (PrtScn)",
                        |p, r| icons::draw_camera(p, r, egui::Color32::BLACK),
                    )
                    .clicked()
                    {
                        action = FloatingBarAction::Screenshot;
                    }

                    // Expand Detailed Clipboard Manager button
                    if icons::icon_button(
                        ui,
                        28.0,
                        ACCENT_YELLOW,
                        BORDER_BLACK,
                        "Open Clipboard Manager (Win+V)",
                        |p, r| icons::draw_grid(p, r, egui::Color32::BLACK),
                    )
                    .clicked()
                    {
                        action = FloatingBarAction::Expand;
                    }

                    // Minimize to tray button
                    if icons::icon_button(
                        ui,
                        28.0,
                        BG_SURFACE,
                        ACCENT_CORAL,
                        "Minimize to System Tray",
                        |p, r| icons::draw_minus(p, r, TEXT_PRIMARY),
                    )
                    .clicked()
                    {
                        action = FloatingBarAction::MinimizeToTray;
                    }
                });
                row.response.rect
            });

        // Measure EXACT tight inner content bounds (never the expanded panel width!)
        let content_w = content_rect.inner.width() + 23.0;
        let content_h = content_rect.inner.height() + 17.0;
        let desired = vec2(
            content_w.clamp(170.0, 1280.0).round(),
            content_h.clamp(46.0, 56.0).round(),
        );
        if (desired.x - self.last_sent_size.x).abs() > 2.0
            || (desired.y - self.last_sent_size.y).abs() > 2.0
        {
            self.last_sent_size = desired;
            ui.ctx()
                .send_viewport_cmd(egui::ViewportCommand::InnerSize(desired));
        }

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
