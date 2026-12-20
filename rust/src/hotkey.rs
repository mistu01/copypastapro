//! Global low-level Windows keyboard hook (`WH_KEYBOARD_LL`).
//! - Intercepts `Win+V` (with `VK 0xE8` Start Menu masking).
//! - Intercepts `PrintScreen` for the screenshot overlay.
//! - Configures registry override for native Windows clipboard history.

use crate::state::{emit, AppEvent};
use crossbeam_channel::Sender;
use std::ptr;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::OnceLock;
use std::thread;
use windows_sys::Win32::Foundation::{LPARAM, LRESULT, WPARAM};
use windows_sys::Win32::System::Registry::{
    RegCloseKey, RegCreateKeyExW, RegSetValueExW, HKEY_CURRENT_USER, KEY_SET_VALUE, REG_DWORD,
    REG_OPTION_NON_VOLATILE,
};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    keybd_event, GetAsyncKeyState, KEYEVENTF_KEYUP, VK_CONTROL, VK_LWIN, VK_MENU, VK_RWIN,
    VK_SNAPSHOT, VK_V,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, DispatchMessageW, GetMessageW, SetWindowsHookExW, TranslateMessage,
    UnhookWindowsHookEx, HHOOK, KBDLLHOOKSTRUCT, MSG, WH_KEYBOARD_LL, WM_KEYDOWN, WM_SYSKEYDOWN,
};

#[derive(Default)]
pub struct HookConfig {
    pub intercept_win_v: AtomicBool,
    pub screenshot_enabled: AtomicBool,
}

static HOOK_TX: OnceLock<Sender<AppEvent>> = OnceLock::new();
static HOOK_CFG: OnceLock<HookConfig> = OnceLock::new();

pub fn config() -> &'static HookConfig {
    HOOK_CFG.get_or_init(|| {
        let cfg = HookConfig::default();
        cfg.intercept_win_v.store(true, Ordering::Relaxed);
        cfg.screenshot_enabled.store(true, Ordering::Relaxed);
        cfg
    })
}

pub fn configure_windows_clipboard_override(disable_native: bool) {
    let subkey: Vec<u16> = "Software\\Microsoft\\Clipboard\0".encode_utf16().collect();
    let value_name: Vec<u16> = "EnableClipboardHistory\0".encode_utf16().collect();
    let val: u32 = if disable_native { 0 } else { 1 };
    unsafe {
        let mut hkey = ptr::null_mut();
        if RegCreateKeyExW(
            HKEY_CURRENT_USER,
            subkey.as_ptr(),
            0,
            ptr::null(),
            REG_OPTION_NON_VOLATILE,
            KEY_SET_VALUE,
            ptr::null(),
            &mut hkey,
            ptr::null_mut(),
        ) == 0
        {
            RegSetValueExW(
                hkey,
                value_name.as_ptr(),
                0,
                REG_DWORD,
                &val as *const u32 as *const u8,
                std::mem::size_of::<u32>() as u32,
            );
            RegCloseKey(hkey);
        }
    }
}

pub fn start_hooks(intercept_win_v: bool, screenshot_enabled: bool, tx: Sender<AppEvent>) {
    let cfg = config();
    cfg.intercept_win_v.store(intercept_win_v, Ordering::Relaxed);
    cfg.screenshot_enabled
        .store(screenshot_enabled, Ordering::Relaxed);

    if intercept_win_v {
        configure_windows_clipboard_override(true);
    }

    let _ = HOOK_TX.set(tx);

    thread::spawn(move || unsafe {
        let kb_hook: HHOOK =
            SetWindowsHookExW(WH_KEYBOARD_LL, Some(keyboard_proc), ptr::null_mut(), 0);

        let mut msg: MSG = std::mem::zeroed();
        while GetMessageW(&mut msg, ptr::null_mut(), 0, 0) > 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }

        if !kb_hook.is_null() {
            UnhookWindowsHookEx(kb_hook);
        }
    });
}

fn is_vk_down(vk: u16) -> bool {
    unsafe { (GetAsyncKeyState(vk as i32) as u16) & 0x8000 != 0 }
}

unsafe extern "system" fn keyboard_proc(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code >= 0 && lparam != 0 {
        let kb = &*(lparam as *const KBDLLHOOKSTRUCT);
        let vk = kb.vkCode as u16;
        let msg = wparam as u32;
        let is_down = msg == WM_KEYDOWN || msg == WM_SYSKEYDOWN;

        if is_down {
            let cfg = config();
            // Always read live hardware key state from Windows so missed KEYUP events
            // (e.g. Win+L lock screen, UAC, elevated windows) can never leave Win/Ctrl stuck.
            let win = is_vk_down(VK_LWIN) || is_vk_down(VK_RWIN);
            let ctrl = is_vk_down(VK_CONTROL) || is_vk_down(0xA2) || is_vk_down(0xA3);
            let alt = is_vk_down(VK_MENU) || is_vk_down(0xA4) || is_vk_down(0xA5);

            // Win + V (mask Win key with unassigned VK 0xE8 so releasing Win never opens Start Menu)
            if vk == VK_V && win && !ctrl && !alt && cfg.intercept_win_v.load(Ordering::Relaxed) {
                keybd_event(0xE8, 0, 0, 0);
                keybd_event(0xE8, 0, KEYEVENTF_KEYUP, 0);
                if let Some(tx) = HOOK_TX.get() {
                    emit(tx, AppEvent::ToggleDetailedWindow);
                }
                return 1;
            }

            // PrintScreen
            if vk == VK_SNAPSHOT && cfg.screenshot_enabled.load(Ordering::Relaxed) {
                if let Some(tx) = HOOK_TX.get() {
                    emit(tx, AppEvent::TriggerScreenshot);
                }
                return 1;
            }
        }
    }

    CallNextHookEx(ptr::null_mut(), code, wparam, lparam)
}
