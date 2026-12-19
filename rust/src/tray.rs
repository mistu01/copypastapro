//! System tray icon and context menu using `tray-icon`.

use crate::state::AppEvent;
use crate::version::APP_NAME;
use crossbeam_channel::Sender;
use tray_icon::menu::{Menu, MenuEvent, MenuItem, PredefinedMenuItem};
use tray_icon::{Icon, MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};

pub struct TrayController {
    _tray: TrayIcon,
}

impl TrayController {
    pub fn new(tx: Sender<AppEvent>) -> Result<Self, String> {
        let menu = Menu::new();
        let item_open = MenuItem::with_id("open", "Open Clipboard Manager (Win + V)", true, None);
        let item_shot = MenuItem::with_id("screenshot", "Take Screenshot (PrtScn)", true, None);
        let item_bar = MenuItem::with_id("toggle_bar", "Toggle Floating Bar / Island", true, None);
        let item_2fa = MenuItem::with_id("add_2fa", "Add 2FA Account...", true, None);
        let item_settings = MenuItem::with_id("settings", "Settings", true, None);
        let item_exit = MenuItem::with_id("exit", format!("Exit {APP_NAME}"), true, None);

        let _ = menu.append(&item_open);
        let _ = menu.append(&item_shot);
        let _ = menu.append(&item_bar);
        let _ = menu.append(&item_2fa);
        let _ = menu.append(&PredefinedMenuItem::separator());
        let _ = menu.append(&item_settings);
        let _ = menu.append(&item_exit);

        let icon = load_or_generate_icon();
        let tray = TrayIconBuilder::new()
            .with_menu(Box::new(menu))
            .with_tooltip(format!("{APP_NAME} - Windows Clipboard Manager & 2FA"))
            .with_icon(icon)
            .build()
            .map_err(|e| format!("Failed to create tray icon: {e}"))?;

        let tx_menu = tx.clone();
        std::thread::spawn(move || {
            let rx = MenuEvent::receiver();
            while let Ok(ev) = rx.recv() {
                match ev.id.0.as_str() {
                    "open" => {
                        let _ = tx_menu.send(AppEvent::ToggleDetailedWindow);
                    }
                    "screenshot" => {
                        let _ = tx_menu.send(AppEvent::TriggerScreenshot);
                    }
                    "toggle_bar" => {
                        let _ = tx_menu.send(AppEvent::ToggleFloatingBar);
                    }
                    "add_2fa" => {
                        let _ = tx_menu.send(AppEvent::OpenAddTotp);
                    }
                    "settings" => {
                        let _ = tx_menu.send(AppEvent::OpenSettings);
                    }
                    "exit" => {
                        let _ = tx_menu.send(AppEvent::Exit);
                    }
                    _ => {}
                }
            }
        });

        std::thread::spawn(move || {
            let rx = TrayIconEvent::receiver();
            while let Ok(ev) = rx.recv() {
                if let TrayIconEvent::Click {
                    button: MouseButton::Left,
                    button_state: MouseButtonState::Up,
                    ..
                } = ev
                {
                    let _ = tx.send(AppEvent::TrayPrimaryClick);
                }
            }
        });

        Ok(Self { _tray: tray })
    }
}

fn load_or_generate_icon() -> Icon {
    // Embed or generate a crisp 32x32 Neobrutalist yellow/black brand icon
    let bytes = include_bytes!("../../app_icon.png");
    if let Ok(img) = image::load_from_memory(bytes) {
        let rgba = img.to_rgba8();
        let (w, h) = rgba.dimensions();
        if let Ok(icon) = Icon::from_rgba(rgba.into_raw(), w, h) {
            return icon;
        }
    }

    let size = 32usize;
    let mut data = vec![0u8; size * size * 4];
    for y in 0..size {
        for x in 0..size {
            let idx = (y * size + x) * 4;
            let border = x < 3 || y < 3 || x >= size - 3 || y >= size - 3;
            let color = if border {
                [0, 0, 0, 255]
            } else {
                [0xFF, 0xE6, 0x00, 255]
            };
            data[idx..idx + 4].copy_from_slice(&color);
        }
    }
    Icon::from_rgba(data, size as u32, size as u32).expect("fallback tray icon")
}
