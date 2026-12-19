//! Mistus Copy Pasta (Native Rust Port)
//! Fast, low-memory Windows clipboard manager, screenshot suite, and 2FA TOTP authenticator.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod clipboard;
mod database;
mod hotkey;
mod icons;
mod image_helper;
mod paste_helper;
mod security;
mod state;
mod theme;
mod totp;
mod tray;
mod ui;
mod version;

use crossbeam_channel::{unbounded, Receiver, Sender};
use database::Database;
use eframe::egui;
use paste_helper::PasteHelper;
use state::AppEvent;
use std::ptr;
use std::time::{Duration, Instant};
use tray::TrayController;
use ui::detailed_window::{DetailedAction, DetailedTab, DetailedWindow};
use ui::floating_bar::{FloatingBar, FloatingBarAction};
use ui::screenshot_overlay::{ScreenshotAction, ScreenshotOverlay};
use ui::selection_badge::SelectionBadgeState;
use ui::toast::ToastState;
use ui::totp_dialog::TotpDialog;
use version::{APP_MUTEX_NAME, APP_NAME};
use windows_sys::Win32::Foundation::{GetLastError, ERROR_ALREADY_EXISTS, HANDLE};
use windows_sys::Win32::System::Threading::CreateMutexW;
use windows_sys::Win32::UI::WindowsAndMessaging::{GetSystemMetrics, SM_CXSCREEN, SM_CYSCREEN};

fn load_window_icon() -> egui::IconData {
    let bytes = include_bytes!("../../app_icon.png");
    if let Ok(img) = image::load_from_memory(bytes) {
        let rgba = img.to_rgba8();
        let (width, height) = rgba.dimensions();
        return egui::IconData {
            rgba: rgba.into_raw(),
            width,
            height,
        };
    }
    egui::IconData {
        rgba: vec![0xFF, 0xE6, 0x00, 0xFF],
        width: 1,
        height: 1,
    }
}

fn check_single_instance() -> Option<HANDLE> {
    let wide: Vec<u16> = APP_MUTEX_NAME
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();
    unsafe {
        let mutex = CreateMutexW(ptr::null(), 0, wide.as_ptr());
        if mutex.is_null() || GetLastError() == ERROR_ALREADY_EXISTS {
            return None;
        }
        Some(mutex)
    }
}

fn load_bar_position(db: &Database) -> egui::Pos2 {
    let x = db.get_i64_setting("floating_bar_x", -1);
    let y = db.get_i64_setting("floating_bar_y", -1);
    unsafe {
        let sw = GetSystemMetrics(SM_CXSCREEN).max(800) as f32;
        let sh = GetSystemMetrics(SM_CYSCREEN).max(600) as f32;
        if x >= 0 && y >= 0 && (x as f32) < sw - 80.0 && (y as f32) < sh - 40.0 {
            egui::pos2(x as f32, y as f32)
        } else {
            egui::pos2(((sw - 520.0) * 0.5).max(20.0), (sh - 120.0).max(20.0))
        }
    }
}

fn load_detailed_position(db: &Database) -> egui::Pos2 {
    let x = db.get_i64_setting("detailed_window_x", -1);
    let y = db.get_i64_setting("detailed_window_y", -1);
    unsafe {
        let sw = GetSystemMetrics(SM_CXSCREEN).max(800) as f32;
        let sh = GetSystemMetrics(SM_CYSCREEN).max(600) as f32;
        if x >= 0 && y >= 0 && (x as f32) < sw - 80.0 && (y as f32) < sh - 80.0 {
            egui::pos2(x as f32, y as f32)
        } else {
            // Default to the right side of the screen if no saved position exists
            egui::pos2((sw - 470.0 - 24.0).max(20.0), ((sh - 630.0) * 0.5).max(20.0))
        }
    }
}

struct CopyPastaApp {
    db: Database,
    paste_helper: PasteHelper,
    _tray: Option<TrayController>,
    rx: Receiver<AppEvent>,
    _tx: Sender<AppEvent>,
    floating_bar: FloatingBar,
    detailed_window: DetailedWindow,
    screenshot_overlay: ScreenshotOverlay,
    selection_badge: SelectionBadgeState,
    totp_dialog: TotpDialog,
    toast: ToastState,
    should_exit: bool,
    bar_pos: egui::Pos2,
    bar_pos_dirty_at: Option<Instant>,
    detailed_pos: egui::Pos2,
    detailed_pos_dirty_at: Option<Instant>,
    focus_detailed_next: bool,
}

impl CopyPastaApp {
    fn new(
        cc: &eframe::CreationContext<'_>,
        db: Database,
        paste_helper: PasteHelper,
        tx: Sender<AppEvent>,
        rx: Receiver<AppEvent>,
    ) -> Self {
        theme::apply_neobrutalist_style(&cc.egui_ctx);
        state::register_ui_context(cc.egui_ctx.clone());

        let tray = TrayController::new(tx.clone()).ok();
        let floating_bar = FloatingBar::new(&db);
        let detailed_window = DetailedWindow::new(&db);

        let bar_pos = load_bar_position(&db);
        let detailed_pos = load_detailed_position(&db);
        Self {
            db,
            paste_helper,
            _tray: tray,
            rx,
            _tx: tx,
            floating_bar,
            detailed_window,
            screenshot_overlay: ScreenshotOverlay::new(),
            selection_badge: SelectionBadgeState::default(),
            totp_dialog: TotpDialog::new(),
            toast: ToastState::default(),
            should_exit: false,
            bar_pos,
            bar_pos_dirty_at: None,
            detailed_pos,
            detailed_pos_dirty_at: None,
            focus_detailed_next: false,
        }
    }

    fn flush_positions(&mut self, force: bool) {
        let delay = Duration::from_millis(400);
        if let Some(t) = self.bar_pos_dirty_at {
            if force || t.elapsed() >= delay {
                self.db
                    .set_setting("floating_bar_x", &(self.bar_pos.x.round() as i64).to_string());
                self.db
                    .set_setting("floating_bar_y", &(self.bar_pos.y.round() as i64).to_string());
                self.bar_pos_dirty_at = None;
            }
        }
        if let Some(t) = self.detailed_pos_dirty_at {
            if force || t.elapsed() >= delay {
                self.db.set_setting(
                    "detailed_window_x",
                    &(self.detailed_pos.x.round() as i64).to_string(),
                );
                self.db.set_setting(
                    "detailed_window_y",
                    &(self.detailed_pos.y.round() as i64).to_string(),
                );
                self.detailed_pos_dirty_at = None;
            }
        }
    }

    fn open_detailed(&mut self) {
        self.paste_helper.capture_foreground_window();
        self.detailed_window.refresh_all(&self.db);
        self.detailed_window.visible = true;
        self.focus_detailed_next = true;
    }

    fn process_events(&mut self) {
        while let Ok(ev) = self.rx.try_recv() {
            match ev {
                AppEvent::ToggleDetailedWindow => {
                    if self.detailed_window.visible {
                        self.detailed_window.visible = false;
                    } else {
                        self.open_detailed();
                    }
                }
                AppEvent::OpenSettings => {
                    self.detailed_window.active_tab = DetailedTab::Settings;
                    self.open_detailed();
                }
                AppEvent::OpenAddTotp => {
                    self.detailed_window.active_tab = DetailedTab::TwoFa;
                    self.open_detailed();
                    self.totp_dialog.open_fresh();
                }
                AppEvent::TriggerScreenshot => {
                    self.detailed_window.visible = false;
                    self.selection_badge.hide();
                    self.screenshot_overlay.capture_and_open();
                }
                AppEvent::ToggleFloatingBar => {
                    let next = !self.floating_bar.visible;
                    self.floating_bar.visible = next;
                    self.db.set_bool_setting("floating_bar_enabled", next);
                    if next {
                        self.floating_bar.refresh(&self.db);
                    }
                }
                AppEvent::TrayPrimaryClick => {
                    if !self.floating_bar.visible {
                        self.floating_bar.visible = true;
                        self.db.set_bool_setting("floating_bar_enabled", true);
                        self.floating_bar.refresh(&self.db);
                    } else if self.detailed_window.visible {
                        self.detailed_window.visible = false;
                    } else {
                        self.open_detailed();
                    }
                }
                AppEvent::SelectionDetected { x, y } => {
                    self.selection_badge.show_at(x, y);
                }
                AppEvent::SelectionCCopy => {
                    self.selection_badge.hide();
                    self.paste_helper.copy_selection_async();
                }
                AppEvent::SelectionCancelled => {
                    self.selection_badge.hide();
                }
                AppEvent::ClipboardUpdated => {
                    self.floating_bar.refresh(&self.db);
                    if self.detailed_window.visible {
                        self.detailed_window.refresh_all(&self.db);
                    }
                }
                AppEvent::Toast(msg) => {
                    self.toast.show(msg);
                }
                AppEvent::Exit => {
                    self.should_exit = true;
                }
            }
        }
    }
}

impl eframe::App for CopyPastaApp {
    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        [0.0, 0.0, 0.0, 0.0]
    }

    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.process_events();
        self.flush_positions(false);

        if self.should_exit {
            self.flush_positions(true);
            hotkey::configure_windows_clipboard_override(false);
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            return;
        }

        // Keep polling gently as fallback alongside instant wake_ui() calls.
        ctx.request_repaint_after(Duration::from_millis(250));

        // 1. Floating Pill Bar Viewport (paused while screenshot overlay is active to prevent stutter)
        if self.floating_bar.visible && !self.screenshot_overlay.active {
            let vp_id = egui::ViewportId::from_hash_of("floating_bar_vp");
            let builder = egui::ViewportBuilder::default()
                .with_title(format!("{APP_NAME} Bar"))
                .with_position(self.bar_pos)
                .with_inner_size(self.floating_bar.current_size())
                .with_decorations(false)
                .with_transparent(true)
                .with_always_on_top()
                .with_taskbar(false)
                .with_resizable(false);

            ctx.show_viewport_immediate(vp_id, builder, |ctx, _class| {
                // Debounced position save (avoids SQLite disk writes mid-drag!)
                if let Some(outer) = ctx.input(|i| i.viewport().outer_rect) {
                    let pos = outer.min;
                    if pos.x >= 0.0
                        && pos.y >= 0.0
                        && ((pos.x - self.bar_pos.x).abs() > 2.0
                            || (pos.y - self.bar_pos.y).abs() > 2.0)
                    {
                        self.bar_pos = pos;
                        self.bar_pos_dirty_at = Some(Instant::now());
                    }
                }
                if ctx.input(|i| i.viewport().close_requested()) {
                    self.floating_bar.visible = false;
                    self.db.set_bool_setting("floating_bar_enabled", false);
                    return;
                }
                egui::CentralPanel::default()
                    .frame(egui::Frame::NONE.fill(theme::BG_ROOT))
                    .show(ctx, |ui| {
                        match self.floating_bar.render(ui, &self.db, &self.paste_helper) {
                            FloatingBarAction::Expand => {
                                if self.detailed_window.visible {
                                    self.detailed_window.visible = false;
                                } else {
                                    self.open_detailed();
                                }
                            }
                            FloatingBarAction::Screenshot => {
                                self.detailed_window.visible = false;
                                self.screenshot_overlay.capture_and_open();
                            }
                            FloatingBarAction::MinimizeToTray => {
                                self.floating_bar.visible = false;
                                self.db.set_bool_setting("floating_bar_enabled", false);
                                self.toast.show("Minimized to system tray");
                            }
                            FloatingBarAction::Pasted(msg) => {
                                self.toast.show(msg);
                                if self.detailed_window.visible {
                                    self.detailed_window.refresh_all(&self.db);
                                }
                            }
                            FloatingBarAction::ClearedTotp => {
                                self.floating_bar.refresh(&self.db);
                            }
                            FloatingBarAction::None => {}
                        }
                        self.toast.render(ctx);
                    });
            });
        }

        // 2. Detailed Clipboard Manager Flyout Viewport
        if self.detailed_window.visible {
            let vp_id = egui::ViewportId::from_hash_of("detailed_flyout_window");
            let builder = egui::ViewportBuilder::default()
                .with_title(APP_NAME)
                .with_icon(std::sync::Arc::new(load_window_icon()))
                .with_position(self.detailed_pos)
                .with_inner_size(egui::vec2(470.0, 630.0))
                .with_min_inner_size(egui::vec2(380.0, 420.0))
                .with_decorations(false)
                .with_transparent(true)
                .with_always_on_top()
                .with_resizable(true);

            ctx.show_viewport_immediate(vp_id, builder, |ctx, _class| {
                if let Some(outer) = ctx.input(|i| i.viewport().outer_rect) {
                    let pos = outer.min;
                    if pos.x >= 0.0
                        && pos.y >= 0.0
                        && ((pos.x - self.detailed_pos.x).abs() > 2.0
                            || (pos.y - self.detailed_pos.y).abs() > 2.0)
                    {
                        self.detailed_pos = pos;
                        self.detailed_pos_dirty_at = Some(Instant::now());
                    }
                }
                if self.focus_detailed_next {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
                    self.focus_detailed_next = false;
                }
                if ctx.input(|i| i.viewport().close_requested()) {
                    self.detailed_window.visible = false;
                    return;
                }
                egui::CentralPanel::default()
                    .frame(
                        egui::Frame::NONE
                            .fill(egui::Color32::TRANSPARENT)
                            .inner_margin(egui::Margin::same(4)),
                    )
                    .show(ctx, |ui| {
                        match self
                            .detailed_window
                            .render(ui, &self.db, &self.paste_helper)
                        {
                            DetailedAction::Hide => {
                                self.detailed_window.visible = false;
                            }
                            DetailedAction::Screenshot => {
                                self.detailed_window.visible = false;
                                self.screenshot_overlay.capture_and_open();
                            }
                            DetailedAction::OpenAddTotp => {
                                self.totp_dialog.open_fresh();
                            }
                            DetailedAction::Toast(msg) => {
                                self.toast.show(msg);
                                self.floating_bar.refresh(&self.db);
                            }
                            DetailedAction::RefreshBar => {
                                self.floating_bar.refresh(&self.db);
                            }
                            DetailedAction::SettingsChanged => {
                                self.floating_bar.visible =
                                    self.db.get_bool_setting("floating_bar_enabled", true);
                                self.floating_bar.refresh(&self.db);
                            }
                            DetailedAction::None => {}
                        }
                        if let Some(msg) = self.totp_dialog.show(ctx, &self.db) {
                            self.detailed_window.refresh_all(&self.db);
                            self.toast.show(msg);
                        }
                        self.toast.render(ctx);
                    });
            });
        }

        // 3. Screenshot Overlay Viewport
        match self
            .screenshot_overlay
            .render(ctx, &self.db, &self.paste_helper)
        {
            ScreenshotAction::Completed(msg) => {
                self.floating_bar.refresh(&self.db);
                if self.detailed_window.visible {
                    self.detailed_window.refresh_all(&self.db);
                }
                self.toast.show(msg);
            }
            ScreenshotAction::Cancelled => {}
            ScreenshotAction::None => {}
        }

        // 4. Selection Quick-Copy 'C' Badge Viewport
        if self.selection_badge.render(ctx) {
            hotkey::set_selection_mode(false);
            self.paste_helper.copy_selection_async();
        }
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        self.flush_positions(true);
        hotkey::configure_windows_clipboard_override(false);
    }
}

fn main() -> eframe::Result<()> {
    let Some(_mutex) = check_single_instance() else {
        return Ok(());
    };

    let db = Database::open_default().expect("Failed to initialize SQLite database");
    let paste_helper = PasteHelper::new();
    let (tx, rx) = unbounded::<AppEvent>();

    // Start low-level Windows keyboard & mouse hooks
    hotkey::start_hooks(
        db.get_bool_setting("intercept_win_v", true),
        db.get_bool_setting("custom_hotkey_enabled", true),
        db.get_bool_setting("selection_c_copy_enabled", true),
        db.get_bool_setting("screenshot_enabled", true),
        tx.clone(),
    );

    // Start low-overhead clipboard sequence monitor
    clipboard::start_clipboard_monitor(db.clone(), paste_helper.clone(), tx.clone());

    // Keep the root viewport ALWAYS visible as a 1x1 offscreen transparent host so
    // winit/glow NEVER suspend update() when the floating bar is hidden in the tray!
    let native_options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title(format!("{APP_NAME} Host"))
            .with_position(egui::pos2(-32000.0, -32000.0))
            .with_inner_size(egui::vec2(1.0, 1.0))
            .with_decorations(false)
            .with_transparent(true)
            .with_mouse_passthrough(true)
            .with_taskbar(false)
            .with_visible(true)
            .with_resizable(false),
        ..Default::default()
    };

    eframe::run_native(
        APP_NAME,
        native_options,
        Box::new(move |cc| Ok(Box::new(CopyPastaApp::new(cc, db, paste_helper, tx, rx)))),
    )
}
