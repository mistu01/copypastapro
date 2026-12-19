//! Floating quick-copy `'C'` badge displayed briefly near selected text.

use crate::theme::{ACCENT_YELLOW, BG_ROOT, BORDER_BLACK, TEXT_PRIMARY};
use egui::{CornerRadius, Margin, RichText, Stroke, ViewportBuilder, ViewportId};
use std::time::{Duration, Instant};

#[derive(Default)]
pub struct SelectionBadgeState {
    pub visible: bool,
    pub x: i32,
    pub y: i32,
    expires_at: Option<Instant>,
}

impl SelectionBadgeState {
    pub fn show_at(&mut self, x: i32, y: i32) {
        self.visible = true;
        self.x = x + 10;
        self.y = y + 10;
        self.expires_at = Some(Instant::now() + Duration::from_millis(4500));
    }

    pub fn hide(&mut self) {
        self.visible = false;
        self.expires_at = None;
    }

    /// Returns `true` if the user clicked the badge to copy.
    pub fn render(&mut self, ctx: &egui::Context) -> bool {
        if !self.visible {
            return false;
        }
        if let Some(exp) = self.expires_at {
            if Instant::now() >= exp {
                self.hide();
                return false;
            }
        }
        ctx.request_repaint_after(Duration::from_millis(120));

        let mut clicked = false;
        let vp_id = ViewportId::from_hash_of("selection_copy_badge");
        let builder = ViewportBuilder::default()
            .with_title("CopyPasta Selection Badge")
            .with_position(egui::pos2(self.x as f32, self.y as f32))
            .with_inner_size(egui::vec2(106.0, 34.0))
            .with_decorations(false)
            .with_transparent(true)
            .with_always_on_top()
            .with_taskbar(false)
            .with_resizable(false);

        ctx.show_viewport_immediate(vp_id, builder, |ctx, _class| {
            egui::CentralPanel::default()
                .frame(egui::Frame::NONE.fill(egui::Color32::TRANSPARENT))
                .show(ctx, |ui| {
                    let resp = egui::Frame::NONE
                        .fill(BG_ROOT)
                        .stroke(Stroke::new(2.0, BORDER_BLACK))
                        .corner_radius(CornerRadius::same(8))
                        .inner_margin(Margin::symmetric(8, 5))
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                egui::Frame::NONE
                                    .fill(ACCENT_YELLOW)
                                    .stroke(Stroke::new(1.5, BORDER_BLACK))
                                    .corner_radius(CornerRadius::same(4))
                                    .inner_margin(Margin::symmetric(5, 1))
                                    .show(ui, |ui| {
                                        ui.label(
                                            RichText::new("C")
                                                .color(egui::Color32::BLACK)
                                                .strong()
                                                .size(11.5),
                                        );
                                    });
                                ui.label(
                                    RichText::new("Copy")
                                        .color(TEXT_PRIMARY)
                                        .strong()
                                        .size(11.5),
                                );
                            });
                        });
                    if ui
                        .interact(
                            resp.response.rect,
                            egui::Id::new("selection_badge_btn"),
                            egui::Sense::click(),
                        )
                        .clicked()
                    {
                        clicked = true;
                    }
                });
        });

        if clicked {
            self.hide();
        }
        clicked
    }
}
