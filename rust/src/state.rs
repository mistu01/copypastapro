//! Shared event types connecting background Windows threads (hooks, clipboard, tray) to the egui UI.

use std::sync::OnceLock;

static UI_CTX: OnceLock<egui::Context> = OnceLock::new();

pub fn register_ui_context(ctx: egui::Context) {
    let _ = UI_CTX.set(ctx);
}

pub fn wake_ui() {
    if let Some(ctx) = UI_CTX.get() {
        ctx.request_repaint();
    }
}

#[derive(Debug, Clone)]
pub enum AppEvent {
    ToggleDetailedWindow,
    OpenSettings,
    OpenAddTotp,
    TriggerScreenshot,
    ToggleFloatingBar,
    TrayPrimaryClick,
    SelectionDetected { x: i32, y: i32 },
    SelectionCCopy,
    SelectionCancelled,
    ClipboardUpdated,
    Toast(String),
    Exit,
}

pub fn emit(tx: &crossbeam_channel::Sender<AppEvent>, event: AppEvent) {
    let _ = tx.send(event);
    wake_ui();
}
