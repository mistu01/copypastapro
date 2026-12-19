//! Lightweight non-blocking toast notification overlay.

use crate::theme::{ACCENT_YELLOW, BG_ROOT, BORDER_BLACK, TEXT_PRIMARY};
use egui::{Align2, CornerRadius, Margin, RichText, Stroke};
use std::time::{Duration, Instant};

#[derive(Default)]
pub struct ToastState {
    message: Option<String>,
    expires_at: Option<Instant>,
}

impl ToastState {
    pub fn show(&mut self, msg: impl Into<String>) {
        self.message = Some(msg.into());
        self.expires_at = Some(Instant::now() + Duration::from_millis(2400));
    }

    pub fn is_visible(&self) -> bool {
        self.expires_at
            .map(|t| Instant::now() < t)
            .unwrap_or(false)
    }

    pub fn render(&mut self, ctx: &egui::Context) {
        if !self.is_visible() {
            self.message = None;
            self.expires_at = None;
            return;
        }
        let Some(ref msg) = self.message else {
            return;
        };

        ctx.request_repaint_after(Duration::from_millis(120));

        egui::Area::new(egui::Id::new("toast_overlay"))
            .anchor(Align2::CENTER_BOTTOM, egui::vec2(0.0, -18.0))
            .order(egui::Order::Tooltip)
            .interactable(false)
            .show(ctx, |ui| {
                egui::Frame::NONE
                    .fill(BG_ROOT)
                    .stroke(Stroke::new(2.0, BORDER_BLACK))
                    .corner_radius(CornerRadius::same(8))
                    .inner_margin(Margin::symmetric(14, 8))
                    .shadow(egui::Shadow {
                        offset: [3, 3],
                        blur: 0,
                        spread: 0,
                        color: BORDER_BLACK,
                    })
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            crate::icons::inline_icon(ui, 10.0, |p, r| {
                                p.circle_filled(r.center(), r.width() * 0.42, ACCENT_YELLOW);
                            });
                            ui.label(RichText::new(msg).color(TEXT_PRIMARY).strong().size(12.5));
                        });
                    });
            });
    }
}
