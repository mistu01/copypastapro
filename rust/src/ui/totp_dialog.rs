//! Add 2FA TOTP account modal dialog.

use crate::database::Database;
use crate::theme::{ACCENT_CORAL, ACCENT_MINT, ACCENT_YELLOW, BG_ROOT, BORDER_BLACK, TEXT_MUTED};
use crate::totp;
use egui::{CornerRadius, Margin, RichText, Stroke};

#[derive(Default)]
pub struct TotpDialog {
    pub open: bool,
    pub otpauth_uri: String,
    pub issuer: String,
    pub account_name: String,
    pub secret: String,
    pub digits: u32,
    pub period: u32,
    pub error: Option<String>,
}

impl TotpDialog {
    pub fn new() -> Self {
        Self {
            digits: 6,
            period: 30,
            ..Default::default()
        }
    }

    pub fn open_fresh(&mut self) {
        self.open = true;
        self.otpauth_uri.clear();
        self.issuer.clear();
        self.account_name.clear();
        self.secret.clear();
        self.digits = 6;
        self.period = 30;
        self.error = None;
    }

    /// Returns `Some(toast_message)` when a new account is saved.
    pub fn show(&mut self, ctx: &egui::Context, db: &Database) -> Option<String> {
        if !self.open {
            return None;
        }
        let mut saved_msg = None;
        let mut close = false;

        egui::Window::new("Add 2FA Authenticator Account")
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
            .frame(
                egui::Frame::NONE
                    .fill(BG_ROOT)
                    .stroke(Stroke::new(2.5, BORDER_BLACK))
                    .corner_radius(CornerRadius::same(12))
                    .inner_margin(Margin::same(16))
                    .shadow(egui::Shadow {
                        offset: [5, 5],
                        blur: 0,
                        spread: 0,
                        color: BORDER_BLACK,
                    }),
            )
            .show(ctx, |ui| {
                ui.set_width(340.0);
                ui.label(RichText::new("Paste otpauth:// URI (optional)").color(TEXT_MUTED).size(11.5));
                ui.horizontal(|ui| {
                    ui.add(
                        egui::TextEdit::singleline(&mut self.otpauth_uri)
                            .desired_width(250.0)
                            .hint_text("otpauth://totp/Issuer:user?secret=..."),
                    );
                    if ui.button("Parse").clicked() {
                        match totp::parse_otpauth_uri(&self.otpauth_uri) {
                            Ok(parsed) => {
                                self.issuer = parsed.issuer;
                                self.account_name = parsed.account_name;
                                self.secret = parsed.secret;
                                self.digits = parsed.digits;
                                self.period = parsed.period;
                                self.error = None;
                            }
                            Err(e) => self.error = Some(e),
                        }
                    }
                });

                ui.add_space(6.0);
                ui.label(RichText::new("Issuer").color(TEXT_MUTED).size(11.5));
                ui.add(
                    egui::TextEdit::singleline(&mut self.issuer)
                        .desired_width(f32::INFINITY)
                        .hint_text("GitHub, Google, Discord..."),
                );

                ui.label(RichText::new("Account Name").color(TEXT_MUTED).size(11.5));
                ui.add(
                    egui::TextEdit::singleline(&mut self.account_name)
                        .desired_width(f32::INFINITY)
                        .hint_text("you@example.com"),
                );

                ui.label(RichText::new("Base32 Secret Key").color(TEXT_MUTED).size(11.5));
                ui.add(
                    egui::TextEdit::singleline(&mut self.secret)
                        .desired_width(f32::INFINITY)
                        .password(true)
                        .hint_text("JBSWY3DPEHPK3PXP"),
                );

                if let Some(ref err) = self.error {
                    ui.add_space(4.0);
                    ui.label(RichText::new(err).color(ACCENT_CORAL).strong().size(11.5));
                }

                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    let save_btn = egui::Button::new(
                        RichText::new("Save Account").color(egui::Color32::BLACK).strong(),
                    )
                    .fill(ACCENT_MINT)
                    .stroke(Stroke::new(2.0, BORDER_BLACK));

                    if ui.add(save_btn).clicked() {
                        let cleaned = totp::clean_secret(&self.secret);
                        if self.issuer.trim().is_empty() {
                            self.error = Some("Please enter an issuer name.".to_string());
                        } else if !totp::validate_secret(&cleaned) {
                            self.error = Some("Invalid Base32 secret key.".to_string());
                        } else {
                            let acct = if self.account_name.trim().is_empty() {
                                "Account"
                            } else {
                                self.account_name.trim()
                            };
                            match db.add_totp_account(
                                self.issuer.trim(),
                                acct,
                                &cleaned,
                                self.digits,
                                self.period,
                                "SHA1",
                            ) {
                                Ok(_) => {
                                    saved_msg = Some(format!(
                                        "Added 2FA account: {}",
                                        self.issuer.trim()
                                    ));
                                    close = true;
                                }
                                Err(e) => self.error = Some(e),
                            }
                        }
                    }

                    let cancel_btn = egui::Button::new(
                        RichText::new("Cancel").color(egui::Color32::BLACK).strong(),
                    )
                    .fill(ACCENT_YELLOW)
                    .stroke(Stroke::new(2.0, BORDER_BLACK));
                    if ui.add(cancel_btn).clicked() {
                        close = true;
                    }
                });
            });

        if close {
            self.open = false;
        }
        saved_msg
    }
}
