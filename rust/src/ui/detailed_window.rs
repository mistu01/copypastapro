//! Main Clipboard Manager flyout window (History, Pinned, 2FA, Settings).

use crate::clipboard;
use crate::database::{ClipboardItem, Database, TotpAccount};
use crate::hotkey;
use crate::icons;
use crate::image_helper::{dynamic_to_color_image, format_file_size};
use crate::paste_helper::PasteHelper;
use crate::theme::{
    badge, content_type_color, ACCENT_CORAL, ACCENT_CYAN, ACCENT_MINT, ACCENT_YELLOW, BG_ROOT,
    BG_SURFACE, BG_TAB_BAR, BORDER_BLACK, TEXT_MUTED, TEXT_PRIMARY,
};
use crate::totp;
use crate::version::{APP_NAME, APP_VERSION};
use egui::{CornerRadius, Margin, RichText, Stroke, TextureHandle};
use std::collections::HashMap;
use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DetailedTab {
    History,
    Pinned,
    TwoFa,
    Settings,
}

pub enum DetailedAction {
    None,
    Hide,
    Screenshot,
    OpenAddTotp,
    Toast(String),
    RefreshBar,
    SettingsChanged,
}

pub struct DetailedWindow {
    pub visible: bool,
    pub active_tab: DetailedTab,
    pub search_query: String,
    items: Vec<ClipboardItem>,
    pinned_items: Vec<ClipboardItem>,
    totp_accounts: Vec<TotpAccount>,
    thumb_cache: HashMap<String, TextureHandle>,
    dragging_pinned_id: Option<i64>,
    drag_pinned_label: String,
}

impl DetailedWindow {
    pub fn new(db: &Database) -> Self {
        let mut win = Self {
            visible: false,
            active_tab: DetailedTab::History,
            search_query: String::new(),
            items: Vec::new(),
            pinned_items: Vec::new(),
            totp_accounts: Vec::new(),
            thumb_cache: HashMap::new(),
            dragging_pinned_id: None,
            drag_pinned_label: String::new(),
        };
        win.refresh_all(db);
        win
    }

    pub fn refresh_all(&mut self, db: &Database) {
        self.items = db.get_history(&self.search_query, None);
        self.pinned_items = db.get_pinned_items();
        self.totp_accounts = db.get_totp_accounts();
    }

    pub fn render(
        &mut self,
        ui: &mut egui::Ui,
        db: &Database,
        paste_helper: &PasteHelper,
    ) -> DetailedAction {
        let mut action = DetailedAction::None;

        egui::Frame::NONE
            .fill(BG_ROOT)
            .stroke(Stroke::new(2.5_f32, BORDER_BLACK))
            .corner_radius(CornerRadius::same(12))
            .inner_margin(Margin::same(12))
            .shadow(egui::Shadow {
                offset: [4, 4],
                blur: 0,
                spread: 0,
                color: BORDER_BLACK,
            })
            .show(ui, |ui| {
                // Header bar (grip, title, and empty spacer are draggable with zero button overlap)
                ui.horizontal(|ui| {
                    let grip = icons::grip_widget(ui, 20.0, 26.0, ACCENT_YELLOW);
                    if grip.drag_started_by(egui::PointerButton::Primary) {
                        ui.ctx().send_viewport_cmd(egui::ViewportCommand::StartDrag);
                    }
                    icons::inline_icon(ui, 18.0, |p, r| {
                        icons::draw_clipboard(p, r, ACCENT_YELLOW);
                    });
                    let title = ui
                        .add(
                            egui::Label::new(
                                RichText::new(APP_NAME)
                                    .color(ACCENT_YELLOW)
                                    .strong()
                                    .size(15.0),
                            )
                            .sense(egui::Sense::drag()),
                        )
                        .on_hover_cursor(egui::CursorIcon::Grab);
                    if title.drag_started_by(egui::PointerButton::Primary) {
                        ui.ctx().send_viewport_cmd(egui::ViewportCommand::StartDrag);
                    }
                    badge(
                        ui,
                        &format!("v{APP_VERSION}"),
                        ACCENT_MINT,
                        egui::Color32::BLACK,
                    );

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if icons::icon_button(
                            ui,
                            28.0,
                            ACCENT_CORAL,
                            BORDER_BLACK,
                            "Close (Esc)",
                            |p, r| icons::draw_close(p, r, egui::Color32::WHITE),
                        )
                        .clicked()
                        {
                            action = DetailedAction::Hide;
                        }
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
                            action = DetailedAction::Screenshot;
                        }
                        let spacer_w = ui.available_width().max(0.0);
                        if spacer_w > 4.0 {
                            let spacer = ui
                                .allocate_response(egui::vec2(spacer_w, 26.0), egui::Sense::drag())
                                .on_hover_cursor(egui::CursorIcon::Grab);
                            if spacer.drag_started_by(egui::PointerButton::Primary) {
                                ui.ctx().send_viewport_cmd(egui::ViewportCommand::StartDrag);
                            }
                        }
                    });
                });

                ui.add_space(6.0);

                // Search bar (for History/Pinned)
                if matches!(self.active_tab, DetailedTab::History | DetailedTab::Pinned) {
                    egui::Frame::NONE
                        .fill(BG_SURFACE)
                        .stroke(Stroke::new(2.0_f32, BORDER_BLACK))
                        .corner_radius(CornerRadius::same(8))
                        .inner_margin(Margin::symmetric(8, 4))
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                icons::inline_icon(ui, 14.0, |p, r| {
                                    icons::draw_search(p, r, TEXT_MUTED);
                                });
                                let prev = self.search_query.clone();
                                let resp = ui.add(
                                    egui::TextEdit::singleline(&mut self.search_query)
                                        .frame(false)
                                        .desired_width(f32::INFINITY)
                                        .hint_text("Search clipboard history..."),
                                );
                                if resp.changed() && self.search_query != prev {
                                    self.items = db.get_history(&self.search_query, None);
                                }
                            });
                        });
                    ui.add_space(6.0);
                }

                // Segmented tab bar (equal width, never overflows)
                egui::Frame::NONE
                    .fill(BG_TAB_BAR)
                    .stroke(Stroke::new(2.0_f32, BORDER_BLACK))
                    .corner_radius(CornerRadius::same(9))
                    .inner_margin(Margin::same(4))
                    .show(ui, |ui| {
                        ui.columns(4, |cols| {
                            let tabs = [
                                (DetailedTab::History, format!("History ({})", self.items.len())),
                                (DetailedTab::Pinned, format!("Pinned ({})", self.pinned_items.len())),
                                (DetailedTab::TwoFa, format!("2FA ({})", self.totp_accounts.len())),
                                (DetailedTab::Settings, "Settings".to_string()),
                            ];
                            for (i, (tab, label)) in tabs.into_iter().enumerate() {
                                let selected = self.active_tab == tab;
                                let btn = egui::Button::new(
                                    RichText::new(label)
                                        .color(if selected {
                                            egui::Color32::BLACK
                                        } else {
                                            TEXT_PRIMARY
                                        })
                                        .strong()
                                        .size(11.5),
                                )
                                .fill(if selected { ACCENT_YELLOW } else { BG_SURFACE })
                                .stroke(Stroke::new(1.5_f32, BORDER_BLACK))
                                .corner_radius(CornerRadius::same(6));
                                if cols[i]
                                    .add_sized([cols[i].available_width(), 26.0], btn)
                                    .clicked()
                                {
                                    if self.active_tab != tab {
                                        self.dragging_pinned_id = None;
                                        self.drag_pinned_label.clear();
                                    }
                                    self.active_tab = tab;
                                    self.refresh_all(db);
                                }
                            }
                        });
                    });

                ui.add_space(8.0);

                // Tab body
                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show(ui, |ui| match self.active_tab {
                        DetailedTab::History => {
                            let items = self.items.clone();
                            self.render_items_list(ui, db, paste_helper, &items, false, &mut action);
                        }
                        DetailedTab::Pinned => {
                            let items = self.pinned_items.clone();
                            self.render_items_list(ui, db, paste_helper, &items, true, &mut action);
                        }
                        DetailedTab::TwoFa => {
                            self.render_totp_tab(ui, db, paste_helper, &mut action);
                        }
                        DetailedTab::Settings => {
                            self.render_settings_tab(ui, db, &mut action);
                        }
                    });
            });

        if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
            if self.dragging_pinned_id.is_some() {
                self.dragging_pinned_id = None;
                self.drag_pinned_label.clear();
            } else {
                action = DetailedAction::Hide;
            }
        }

        action
    }

    fn render_items_list(
        &mut self,
        ui: &mut egui::Ui,
        db: &Database,
        paste_helper: &PasteHelper,
        items: &[ClipboardItem],
        is_pinned_tab: bool,
        action: &mut DetailedAction,
    ) {
        if is_pinned_tab {
            let mut max_pinned = db.get_i64_setting("max_pinned_slots", 20).clamp(1, 50);
            let total_pinned = db.get_pinned_count();
            egui::Frame::NONE
                .fill(BG_TAB_BAR)
                .stroke(Stroke::new(1.5_f32, BORDER_BLACK))
                .corner_radius(CornerRadius::same(8))
                .inner_margin(Margin::symmetric(10, 6))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        badge(
                            ui,
                            &format!("{total_pinned}/{max_pinned}"),
                            ACCENT_YELLOW,
                            egui::Color32::BLACK,
                        );
                        ui.label(
                            RichText::new("Max pinned entries:")
                                .color(TEXT_MUTED)
                                .size(11.5)
                                .strong(),
                        );
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui
                                .add_sized(
                                    [130.0, 18.0],
                                    egui::Slider::new(&mut max_pinned, 1..=50),
                                )
                                .changed()
                            {
                                db.set_setting("max_pinned_slots", &max_pinned.to_string());
                                self.pinned_items = db.get_pinned_items();
                                *action = DetailedAction::SettingsChanged;
                            }
                        });
                    });
                });
            ui.add_space(6.0);
        }

        if items.is_empty() {
            ui.add_space(32.0);
            ui.vertical_centered(|ui| {
                ui.label(
                    RichText::new(if is_pinned_tab {
                        "No pinned items yet. Pin any item from History!"
                    } else {
                        "Clipboard history is empty."
                    })
                    .color(TEXT_MUTED)
                    .size(13.0),
                );
            });
            return;
        }

        if !is_pinned_tab {
            ui.horizontal(|ui| {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui
                        .add(
                            egui::Button::new(
                                RichText::new("Clear Unpinned")
                                    .color(egui::Color32::WHITE)
                                    .strong()
                                    .size(11.0),
                            )
                            .fill(ACCENT_CORAL)
                            .stroke(Stroke::new(1.5_f32, BORDER_BLACK)),
                        )
                        .clicked()
                    {
                        let n = db.clear_unpinned_history();
                        self.refresh_all(db);
                        *action = DetailedAction::Toast(format!("Cleared {n} unpinned items"));
                    }
                });
            });
            ui.add_space(4.0);
        }

        let mut needs_refresh = false;
        let card_w = (ui.available_width() - 8.0).max(160.0);
        let active_drag_id = if is_pinned_tab {
            self.dragging_pinned_id
        } else {
            None
        };
        let mut started_drag: Option<(i64, String)> = None;
        let mut card_rects: Vec<(i64, egui::Rect)> = Vec::with_capacity(items.len());

        for item in items {
            let (bg, fg, type_label) = content_type_color(&item.content_type);
            let is_being_dragged = active_drag_id == Some(item.id);
            let card_border = if is_being_dragged {
                ACCENT_CYAN
            } else if item.is_pinned {
                ACCENT_YELLOW
            } else {
                BORDER_BLACK
            };

            let drag_label = if item.content_type == "image" {
                item.image_meta()
                    .map(|m| format!("Image {}x{}", m.width, m.height))
                    .unwrap_or_else(|| "Image".to_string())
            } else {
                let one_line = item
                    .content
                    .replace(['\r', '\n', '\t'], " ")
                    .trim()
                    .to_string();
                let mut chars = one_line.chars();
                let short: String = chars.by_ref().take(24).collect();
                if chars.next().is_some() {
                    format!("{short}…")
                } else {
                    short
                }
            };

            let mut clicked_card = false;
            let mut body_hovered = false;

            let resp = egui::Frame::NONE
                .fill(BG_SURFACE)
                .stroke(Stroke::new(2.0_f32, card_border))
                .corner_radius(CornerRadius::same(9))
                .inner_margin(Margin::symmetric(10, 8))
                .shadow(egui::Shadow {
                    offset: [3, 3],
                    blur: 0,
                    spread: 0,
                    color: BORDER_BLACK,
                })
                .show(ui, |ui| {
                    ui.set_width(card_w - 20.0);
                    ui.horizontal(|ui| {
                        if is_pinned_tab {
                            let grip = icons::grip_widget(ui, 16.0, 20.0, ACCENT_YELLOW);
                            if grip.drag_started_by(egui::PointerButton::Primary) {
                                started_drag = Some((item.id, drag_label.clone()));
                            }
                        }
                        badge(ui, type_label, bg, fg);
                        if item.is_pinned {
                            badge(
                                ui,
                                &format!("#{}", item.pin_slot.unwrap_or(1)),
                                ACCENT_YELLOW,
                                egui::Color32::BLACK,
                            );
                        }
                        if item.is_pill_pinned {
                            badge(ui, "PILL", ACCENT_MINT, egui::Color32::BLACK);
                        }

                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if icons::small_icon_button(ui, 22.0, "Delete", |p, r| {
                                icons::draw_trash(p, r, ACCENT_CORAL);
                            })
                            .clicked()
                            {
                                db.delete_item(item.id);
                                needs_refresh = true;
                            }
                            if icons::small_icon_button(
                                ui,
                                22.0,
                                if item.is_pill_pinned {
                                    "Unpin from Floating Pill Bar"
                                } else {
                                    "Pin to Floating Pill Bar"
                                },
                                |p, r| icons::draw_pill_pin(p, r, ACCENT_MINT, item.is_pill_pinned),
                            )
                            .clicked()
                            {
                                if item.is_pill_pinned {
                                    db.unpin_pill_item(item.id);
                                    *action =
                                        DetailedAction::Toast("Unpinned from pill bar".into());
                                } else {
                                    let (_, msg) = db.pin_pill_item(item.id, 5);
                                    *action = DetailedAction::Toast(msg);
                                }
                                needs_refresh = true;
                            }
                            if icons::small_icon_button(
                                ui,
                                22.0,
                                if item.is_pinned { "Unpin" } else { "Pin" },
                                |p, r| {
                                    icons::draw_pin(
                                        p,
                                        r,
                                        if item.is_pinned {
                                            ACCENT_YELLOW
                                        } else {
                                            TEXT_MUTED
                                        },
                                        item.is_pinned,
                                    );
                                },
                            )
                            .clicked()
                            {
                                if item.is_pinned {
                                    db.unpin_item(item.id);
                                    *action = DetailedAction::Toast("Unpinned item".into());
                                } else {
                                    let (_, msg) = db.pin_item(item.id);
                                    *action = DetailedAction::Toast(msg);
                                }
                                needs_refresh = true;
                            }
                        });
                    });

                    ui.add_space(4.0);

                    let body_out = ui.scope(|ui| {
                        ui.set_min_width((card_w - 20.0).max(120.0));
                        if item.content_type == "image" {
                            if let Some(meta) = item.image_meta() {
                                let thumb_key = meta.hash.clone();
                                let tex = if let Some(t) = self.thumb_cache.get(&thumb_key) {
                                    Some(t.clone())
                                } else {
                                    let p = if !meta.thumb_path.is_empty()
                                        && Path::new(&meta.thumb_path).is_file()
                                    {
                                        &meta.thumb_path
                                    } else {
                                        &meta.image_path
                                    };
                                    image::open(p).ok().map(|img| {
                                        let ci = dynamic_to_color_image(&img);
                                        let handle = ui.ctx().load_texture(
                                            format!("thumb_{thumb_key}"),
                                            ci,
                                            egui::TextureOptions::LINEAR,
                                        );
                                        self.thumb_cache.insert(thumb_key, handle.clone());
                                        handle
                                    })
                                };

                                if let Some(handle) = tex {
                                    ui.add(
                                        egui::Image::new(&handle)
                                            .max_height(88.0)
                                            .corner_radius(CornerRadius::same(6)),
                                    );
                                }
                                ui.label(
                                    RichText::new(format!(
                                        "{} x {}  |  {}  |  {}",
                                        meta.width,
                                        meta.height,
                                        meta.format,
                                        format_file_size(meta.size_bytes)
                                    ))
                                    .color(TEXT_MUTED)
                                    .size(11.0),
                                );
                            } else {
                                ui.label(RichText::new("Image entry").color(TEXT_MUTED));
                            }
                        } else {
                            let preview: String = item
                                .content
                                .lines()
                                .take(3)
                                .collect::<Vec<_>>()
                                .join("\n");
                            let display = if preview.chars().count() > 160 {
                                let s: String = preview.chars().take(160).collect();
                                format!("{s}…")
                            } else {
                                preview
                            };
                            ui.add(
                                egui::Label::new(
                                    RichText::new(display).color(TEXT_PRIMARY).size(12.5),
                                )
                                .wrap(),
                            );
                        }
                    });

                    let body_sense = if is_pinned_tab {
                        egui::Sense::click_and_drag()
                    } else {
                        egui::Sense::click()
                    };
                    let body_resp = ui
                        .interact(
                            body_out.response.rect,
                            egui::Id::new(("clip_body", item.id)),
                            body_sense,
                        )
                        .on_hover_cursor(egui::CursorIcon::PointingHand);

                    if is_pinned_tab && body_resp.drag_started_by(egui::PointerButton::Primary) {
                        started_drag = Some((item.id, drag_label.clone()));
                    }
                    body_hovered = body_resp.hovered();
                    clicked_card = body_resp.clicked();
                });

            if is_pinned_tab {
                card_rects.push((item.id, resp.response.rect));
            }
            if active_drag_id.is_none() && body_hovered {
                ui.painter().rect_stroke(
                    resp.response.rect,
                    CornerRadius::same(9),
                    Stroke::new(2.0_f32, ACCENT_CYAN),
                    egui::StrokeKind::Inside,
                );
            }
            if active_drag_id.is_none() && clicked_card {
                if item.content_type == "image" {
                    if let Some(meta) = item.image_meta() {
                        if clipboard::copy_history_image(&meta, paste_helper) {
                            db.touch_item(item.id);
                            if db.get_bool_setting("auto_paste_on_select", true) {
                                paste_helper.restore_focus_and_paste(None);
                            }
                            *action = DetailedAction::Hide;
                        } else {
                            *action = DetailedAction::Toast("Failed to copy image".into());
                        }
                    }
                } else {
                    clipboard::set_clipboard_text(&item.content, paste_helper);
                    db.touch_item(item.id);
                    if db.get_bool_setting("auto_paste_on_select", true) {
                        paste_helper.restore_focus_and_paste(None);
                    }
                    *action = DetailedAction::Hide;
                }
            }

            ui.add_space(6.0);
        }

        // Complete or render active pinned card drag-and-drop reorder
        if is_pinned_tab {
            if let Some(src_id) = self.dragging_pinned_id {
                let (pointer_pos, primary_down, primary_released) = ui.ctx().input(|i| {
                    (
                        i.pointer.interact_pos().or_else(|| i.pointer.latest_pos()),
                        i.pointer.primary_down(),
                        i.pointer.primary_released(),
                    )
                });
                let target = pointer_pos.and_then(|pos| {
                    card_rects
                        .iter()
                        .find(|(_, r)| {
                            pos.x >= r.min.x - 16.0
                                && pos.x <= r.max.x + 16.0
                                && pos.y >= r.min.y - 3.0
                                && pos.y <= r.max.y + 3.0
                        })
                        .map(|(id, r)| (*id, *r))
                });

                if let Some((tgt_id, tgt_rect)) = target {
                    if tgt_id != src_id {
                        ui.painter().rect_stroke(
                            tgt_rect,
                            CornerRadius::same(9),
                            Stroke::new(3.0_f32, ACCENT_MINT),
                            egui::StrokeKind::Inside,
                        );
                    }
                }

                if let Some(pos) = pointer_pos {
                    let ghost_layer = egui::LayerId::new(
                        egui::Order::Tooltip,
                        egui::Id::new("pinned_drag_ghost"),
                    );
                    let gp = ui.ctx().layer_painter(ghost_layer);
                    let galley = gp.layout_no_wrap(
                        self.drag_pinned_label.clone(),
                        egui::FontId::proportional(11.5),
                        egui::Color32::BLACK,
                    );
                    let ghost_size = galley.size() + egui::vec2(16.0, 8.0);
                    let ghost_rect = egui::Rect::from_center_size(
                        pos + egui::vec2(0.0, -14.0),
                        ghost_size,
                    );
                    gp.rect(
                        ghost_rect,
                        CornerRadius::same(7),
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
                        if tgt_id != src_id && db.swap_pinned_slots(src_id, tgt_id) {
                            needs_refresh = true;
                        }
                    }
                    self.dragging_pinned_id = None;
                    self.drag_pinned_label.clear();
                }
            } else if let Some((id, label)) = started_drag {
                self.dragging_pinned_id = Some(id);
                self.drag_pinned_label = label;
                ui.ctx().request_repaint();
            }
        }

        if needs_refresh {
            self.refresh_all(db);
            if matches!(*action, DetailedAction::None) {
                *action = DetailedAction::RefreshBar;
            }
        }
    }

    fn render_totp_tab(
        &mut self,
        ui: &mut egui::Ui,
        db: &Database,
        paste_helper: &PasteHelper,
        action: &mut DetailedAction,
    ) {
        ui.ctx()
            .request_repaint_after(std::time::Duration::from_millis(500));

        ui.horizontal(|ui| {
            icons::inline_icon(ui, 15.0, |p, r| icons::draw_key(p, r, ACCENT_MINT));
            ui.label(
                RichText::new("2FA Authenticator Vault")
                    .color(ACCENT_MINT)
                    .strong()
                    .size(13.5),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui
                    .add(
                        egui::Button::new(
                            RichText::new("+ Add Account")
                                .color(egui::Color32::BLACK)
                                .strong()
                                .size(11.5),
                        )
                        .fill(ACCENT_MINT)
                        .stroke(Stroke::new(2.0_f32, BORDER_BLACK)),
                    )
                    .clicked()
                {
                    *action = DetailedAction::OpenAddTotp;
                }
            });
        });

        ui.add_space(6.0);

        if let Some(active) = db.get_active_totp() {
            if let Ok(code) = totp::generate_code(&active.secret, active.digits, active.period) {
                egui::Frame::NONE
                    .fill(BG_SURFACE)
                    .stroke(Stroke::new(2.0_f32, ACCENT_MINT))
                    .corner_radius(CornerRadius::same(9))
                    .inner_margin(Margin::same(10))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            badge(ui, "LIVE", ACCENT_MINT, egui::Color32::BLACK);
                            ui.label(
                                RichText::new(format!(
                                    "{} - {}",
                                    active.issuer, active.account_name
                                ))
                                .color(TEXT_PRIMARY)
                                .strong(),
                            );
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    if icons::small_icon_button(ui, 20.0, "Dismiss", |p, r| {
                                        icons::draw_close(p, r, TEXT_MUTED);
                                    })
                                    .clicked()
                                    {
                                        db.clear_active_totp();
                                        *action = DetailedAction::RefreshBar;
                                    }
                                    if ui
                                        .add(
                                            egui::Button::new(
                                                RichText::new(format!(
                                                    "{} ({}s)",
                                                    code.formatted_code, code.time_remaining
                                                ))
                                                .color(egui::Color32::BLACK)
                                                .strong(),
                                            )
                                            .fill(ACCENT_MINT)
                                            .stroke(Stroke::new(1.5_f32, BORDER_BLACK)),
                                        )
                                        .clicked()
                                    {
                                        clipboard::set_clipboard_text(&code.raw_code, paste_helper);
                                        if db.get_bool_setting("auto_paste_on_select", true) {
                                            paste_helper.restore_focus_and_paste(None);
                                        }
                                        *action = DetailedAction::Toast(format!(
                                            "Copied 2FA: {}",
                                            code.formatted_code
                                        ));
                                    }
                                },
                            );
                        });
                    });
                ui.add_space(6.0);
            }
        }

        let accounts = self.totp_accounts.clone();
        if accounts.is_empty() {
            ui.add_space(20.0);
            ui.vertical_centered(|ui| {
                ui.label(
                    RichText::new(
                        "No saved 2FA accounts yet. Copy a Base32 key or click + Add Account.",
                    )
                    .color(TEXT_MUTED),
                );
            });
            return;
        }

        let card_w = (ui.available_width() - 8.0).max(160.0);
        for acc in accounts {
            let code_res = totp::generate_code(&acc.secret, acc.digits, acc.period);
            egui::Frame::NONE
                .fill(BG_SURFACE)
                .stroke(Stroke::new(2.0_f32, BORDER_BLACK))
                .corner_radius(CornerRadius::same(9))
                .inner_margin(Margin::symmetric(10, 8))
                .shadow(egui::Shadow {
                    offset: [3, 3],
                    blur: 0,
                    spread: 0,
                    color: BORDER_BLACK,
                })
                .show(ui, |ui| {
                    ui.set_width(card_w - 20.0);
                    ui.horizontal(|ui| {
                        ui.vertical(|ui| {
                            ui.label(
                                RichText::new(&acc.issuer)
                                    .color(TEXT_PRIMARY)
                                    .strong()
                                    .size(13.0),
                            );
                            ui.label(
                                RichText::new(&acc.account_name)
                                    .color(TEXT_MUTED)
                                    .size(11.0),
                            );
                            ui.label(
                                RichText::new(totp::mask_secret(&acc.secret))
                                    .color(TEXT_MUTED)
                                    .monospace()
                                    .size(10.0),
                            );
                        });

                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if icons::small_icon_button(ui, 22.0, "Delete", |p, r| {
                                icons::draw_trash(p, r, ACCENT_CORAL);
                            })
                            .clicked()
                            {
                                db.delete_totp_account(acc.id);
                                self.refresh_all(db);
                                *action = DetailedAction::Toast("Deleted 2FA account".into());
                            }
                            if let Ok(code) = code_res {
                                if ui
                                    .add(
                                        egui::Button::new(
                                            RichText::new(format!(
                                                "{}  {}s",
                                                code.formatted_code, code.time_remaining
                                            ))
                                            .color(egui::Color32::BLACK)
                                            .strong()
                                            .size(13.5),
                                        )
                                        .fill(if code.time_remaining <= 5 {
                                            ACCENT_CORAL
                                        } else {
                                            ACCENT_YELLOW
                                        })
                                        .stroke(Stroke::new(2.0_f32, BORDER_BLACK)),
                                    )
                                    .clicked()
                                {
                                    clipboard::set_clipboard_text(&code.raw_code, paste_helper);
                                    if db.get_bool_setting("auto_paste_on_select", true) {
                                        paste_helper.restore_focus_and_paste(None);
                                    }
                                    *action = DetailedAction::Toast(format!(
                                        "Copied {} code: {}",
                                        acc.issuer, code.formatted_code
                                    ));
                                }
                            } else {
                                ui.label(RichText::new("Decrypt err").color(ACCENT_CORAL));
                            }
                        });
                    });
                });
            ui.add_space(6.0);
        }
    }

    fn render_settings_tab(
        &mut self,
        ui: &mut egui::Ui,
        db: &Database,
        action: &mut DetailedAction,
    ) {
        let mut changed = false;

        let mut intercept_win_v = db.get_bool_setting("intercept_win_v", true);
        let mut screenshot_on = db.get_bool_setting("screenshot_enabled", true);
        let mut auto_paste = db.get_bool_setting("auto_paste_on_select", true);
        let mut bar_enabled = db.get_bool_setting("floating_bar_enabled", true);
        let mut bar_count = db.get_i64_setting("floating_bar_entry_count", 5);
        let mut max_pinned = db.get_i64_setting("max_pinned_slots", 20).clamp(1, 50);
        let mut max_history = db.get_i64_setting("max_history_count", 500);

        ui.label(RichText::new("Hotkeys & Capture").color(ACCENT_YELLOW).strong());
        if ui
            .checkbox(&mut intercept_win_v, "Intercept Win + V (replace Windows clipboard)")
            .changed()
        {
            db.set_bool_setting("intercept_win_v", intercept_win_v);
            hotkey::config()
                .intercept_win_v
                .store(intercept_win_v, std::sync::atomic::Ordering::Relaxed);
            hotkey::configure_windows_clipboard_override(intercept_win_v);
            changed = true;
        }
        if ui
            .checkbox(&mut screenshot_on, "Enable PrintScreen screenshot overlay")
            .changed()
        {
            db.set_bool_setting("screenshot_enabled", screenshot_on);
            hotkey::config()
                .screenshot_enabled
                .store(screenshot_on, std::sync::atomic::Ordering::Relaxed);
            changed = true;
        }

        ui.add_space(10.0);
        ui.label(
            RichText::new("Behavior & Floating Bar")
                .color(ACCENT_CYAN)
                .strong(),
        );
        if ui
            .checkbox(&mut auto_paste, "Auto-paste into previous window on click")
            .changed()
        {
            db.set_bool_setting("auto_paste_on_select", auto_paste);
            changed = true;
        }
        if ui
            .checkbox(&mut bar_enabled, "Show Floating Pill Bar")
            .changed()
        {
            db.set_bool_setting("floating_bar_enabled", bar_enabled);
            changed = true;
        }

        ui.horizontal(|ui| {
            ui.label("Floating bar items:");
            if ui.add(egui::Slider::new(&mut bar_count, 1..=10)).changed() {
                db.set_setting("floating_bar_entry_count", &bar_count.to_string());
                changed = true;
            }
        });

        ui.horizontal(|ui| {
            ui.label("Max pinned entries:");
            if ui.add(egui::Slider::new(&mut max_pinned, 1..=50)).changed() {
                db.set_setting("max_pinned_slots", &max_pinned.to_string());
                self.refresh_all(db);
                changed = true;
            }
        });

        ui.horizontal(|ui| {
            ui.label("Max history items:");
            if ui.add(egui::Slider::new(&mut max_history, 50..=2000)).changed() {
                db.set_setting("max_history_count", &max_history.to_string());
                changed = true;
            }
        });

        if changed {
            *action = DetailedAction::SettingsChanged;
        }
    }
}
