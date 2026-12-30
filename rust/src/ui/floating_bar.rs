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
    Reordered,
}

pub struct FloatingBar {
    pub visible: bool,
    pub collapsed: bool,
    items: Vec<ClipboardItem>,
    last_sent_size: egui::Vec2,
    dragging_pill_id: Option<i64>,
    drag_pill_label: String,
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
            dragging_pill_id: None,
            drag_pill_label: String::new(),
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
                                            .on_hover_cursor(egui::CursorIcon::PointingHand);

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
                                            "",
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
                    let active_drag_id = self.dragging_pill_id;
                    let mut started_drag: Option<(i64, String)> = None;
                    let mut pinned_rects: Vec<(i64, egui::Rect)> = Vec::new();

                    if !self.collapsed {
                        let items_snapshot = self.items.clone();
                        for item in items_snapshot {
                            let (_, _, _) = content_type_color(&item.content_type);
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

                            let is_being_dragged = active_drag_id == Some(item.id);
                            let border = if is_being_dragged {
                                ACCENT_CYAN
                            } else if item.is_pill_pinned {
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

                            if item.is_pill_pinned {
                                pinned_rects.push((item.id, chip_out.response.rect));
                            }

                            let chip_sense = if item.is_pill_pinned {
                                egui::Sense::click_and_drag()
                            } else {
                                egui::Sense::click()
                            };
                            let chip_resp = ui
                                .interact(
                                    chip_out.response.rect,
                                    egui::Id::new(("pill_chip", item.id)),
                                    chip_sense,
                                )
                                .on_hover_cursor(if item.is_pill_pinned {
                                    egui::CursorIcon::Grab
                                } else {
                                    egui::CursorIcon::PointingHand
                                });

                            if item.is_pill_pinned
                                && chip_resp.drag_started_by(egui::PointerButton::Primary)
                            {
                                started_drag = Some((item.id, label.clone()));
                            }

                            if active_drag_id.is_none() && chip_resp.hovered() {
                                ui.painter().rect_stroke(
                                    chip_out.response.rect,
                                    CornerRadius::same(7),
                                    Stroke::new(2.0_f32, ACCENT_CYAN),
                                    egui::StrokeKind::Inside,
                                );
                            }

                            if active_drag_id.is_none() && chip_resp.clicked() {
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

                    // Complete or render active pill-pinned chip drag-and-drop reorder
                    if !self.collapsed {
                        if let Some(src_id) = self.dragging_pill_id {
                            let (pointer_pos, primary_down, primary_released) =
                                ui.ctx().input(|i| {
                                    (
                                        i.pointer
                                            .interact_pos()
                                            .or_else(|| i.pointer.latest_pos()),
                                        i.pointer.primary_down(),
                                        i.pointer.primary_released(),
                                    )
                                });
                            let target = pointer_pos.and_then(|pos| {
                                pinned_rects
                                    .iter()
                                    .find(|(_, r)| {
                                        pos.x >= r.min.x - 3.0
                                            && pos.x <= r.max.x + 3.0
                                            && pos.y >= r.min.y - 10.0
                                            && pos.y <= r.max.y + 10.0
                                    })
                                    .map(|(id, r)| (*id, *r))
                            });

                            if let Some((tgt_id, tgt_rect)) = target {
                                if tgt_id != src_id {
                                    ui.painter().rect_stroke(
                                        tgt_rect,
                                        CornerRadius::same(7),
                                        Stroke::new(3.0_f32, ACCENT_MINT),
                                        egui::StrokeKind::Inside,
                                    );
                                }
                            }

                            if let Some(pos) = pointer_pos {
                                let bar_center_y = ui.max_rect().center().y;
                                let ghost_layer = egui::LayerId::new(
                                    egui::Order::Tooltip,
                                    egui::Id::new("pill_drag_ghost"),
                                );
                                let gp = ui.ctx().layer_painter(ghost_layer);
                                let galley = gp.layout_no_wrap(
                                    self.drag_pill_label.clone(),
                                    egui::FontId::proportional(11.0),
                                    egui::Color32::BLACK,
                                );
                                let ghost_rect = egui::Rect::from_center_size(
                                    egui::pos2(pos.x, bar_center_y),
                                    galley.size() + vec2(12.0, 6.0),
                                );
                                gp.rect(
                                    ghost_rect,
                                    CornerRadius::same(6),
                                    ACCENT_YELLOW,
                                    Stroke::new(2.0_f32, BORDER_BLACK),
                                    egui::StrokeKind::Inside,
                                );
                                gp.galley(
                                    ghost_rect.center() - galley.size() * 0.5_f32,
                                    galley,
                                    egui::Color32::BLACK,
                                );
                            }

                            ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
                            ui.ctx().request_repaint();

                            if primary_released || !primary_down {
                                if let Some((tgt_id, _)) = target {
                                    if tgt_id != src_id
                                        && db.swap_pill_pinned_slots(src_id, tgt_id)
                                    {
                                        self.refresh(db);
                                        action = FloatingBarAction::Reordered;
                                    }
                                }
                                self.dragging_pill_id = None;
                                self.drag_pill_label.clear();
                            }
                        } else if let Some((id, label)) = started_drag {
                            self.dragging_pill_id = Some(id);
                            self.drag_pill_label = label;
                            ui.ctx().request_repaint();
                        }
                    } else if self.dragging_pill_id.is_some() {
                        self.dragging_pill_id = None;
                        self.drag_pill_label.clear();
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
                        "",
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
                        "",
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
                        "",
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
                        "",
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
