//! Shared event types connecting background Windows threads (hooks, clipboard, tray) to the egui UI.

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
