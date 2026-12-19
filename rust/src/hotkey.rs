//! Global low-level Windows hooks (`WH_KEYBOARD_LL` & `WH_MOUSE_LL`).
//! - Intercepts `Win+V`, `Ctrl+Shift+V`, and `PrintScreen`.
//! - Detects text drag-selection and enables quick `'C'` copy without Ctrl.
//! - Configures registry override for native Windows clipboard history.

use crate::state::{emit, AppEvent};
use crossbeam_channel::Sender;
use std::ptr;
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicU64, Ordering};
use std::sync::OnceLock;
use std::thread;
use std::time::{SystemTime, UNIX_EPOCH};
use windows_sys::Win32::Foundation::{LPARAM, LRESULT, POINT, WPARAM};
use windows_sys::Win32::System::Registry::{
    RegCloseKey, RegCreateKeyExW, RegSetValueExW, HKEY_CURRENT_USER, KEY_SET_VALUE, REG_DWORD,
    REG_OPTION_NON_VOLATILE,
};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    keybd_event, GetAsyncKeyState, KEYEVENTF_KEYUP, VK_C, VK_CONTROL, VK_ESCAPE, VK_LWIN,
    VK_MENU, VK_RWIN, VK_SHIFT, VK_SNAPSHOT, VK_V,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, DispatchMessageW, GetMessageW, SetWindowsHookExW, TranslateMessage,
    UnhookWindowsHookEx, HHOOK, KBDLLHOOKSTRUCT, MSG, MSLLHOOKSTRUCT, WH_KEYBOARD_LL,
    WH_MOUSE_LL, WM_KEYDOWN, WM_KEYUP, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MBUTTONDOWN,
    WM_RBUTTONDOWN, WM_SYSKEYDOWN, WM_SYSKEYUP,
};

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

#[derive(Default)]
pub struct HookConfig {
    pub intercept_win_v: AtomicBool,
    pub custom_hotkey_enabled: AtomicBool,
    pub selection_c_copy_enabled: AtomicBool,
    pub screenshot_enabled: AtomicBool,
    pub selection_mode: AtomicBool,
}

static HOOK_TX: OnceLock<Sender<AppEvent>> = OnceLock::new();
static HOOK_CFG: OnceLock<HookConfig> = OnceLock::new();

static WIN_DOWN: AtomicBool = AtomicBool::new(false);
static CTRL_DOWN: AtomicBool = AtomicBool::new(false);
static SHIFT_DOWN: AtomicBool = AtomicBool::new(false);
static ALT_DOWN: AtomicBool = AtomicBool::new(false);

static MOUSE_DOWN_X: AtomicI32 = AtomicI32::new(0);
static MOUSE_DOWN_Y: AtomicI32 = AtomicI32::new(0);
static MOUSE_DOWN_MS: AtomicU64 = AtomicU64::new(0);

pub fn config() -> &'static HookConfig {
    HOOK_CFG.get_or_init(|| {
        let cfg = HookConfig::default();
        cfg.intercept_win_v.store(true, Ordering::Relaxed);
        cfg.custom_hotkey_enabled.store(true, Ordering::Relaxed);
        cfg.selection_c_copy_enabled.store(true, Ordering::Relaxed);
        cfg.screenshot_enabled.store(true, Ordering::Relaxed);
        cfg
    })
}

pub fn set_selection_mode(enabled: bool) {
    config().selection_mode.store(enabled, Ordering::Relaxed);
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

pub fn start_hooks(
    intercept_win_v: bool,
    custom_hotkey_enabled: bool,
    selection_c_copy_enabled: bool,
    screenshot_enabled: bool,
    tx: Sender<AppEvent>,
) {
    let cfg = config();
    cfg.intercept_win_v.store(intercept_win_v, Ordering::Relaxed);
    cfg.custom_hotkey_enabled
        .store(custom_hotkey_enabled, Ordering::Relaxed);
    cfg.selection_c_copy_enabled
        .store(selection_c_copy_enabled, Ordering::Relaxed);
    cfg.screenshot_enabled
        .store(screenshot_enabled, Ordering::Relaxed);

    if intercept_win_v {
        configure_windows_clipboard_override(true);
    }

    let _ = HOOK_TX.set(tx);

    thread::spawn(move || unsafe {
        let kb_hook: HHOOK = SetWindowsHookExW(WH_KEYBOARD_LL, Some(keyboard_proc), ptr::null_mut(), 0);
        let ms_hook: HHOOK = SetWindowsHookExW(WH_MOUSE_LL, Some(mouse_proc), ptr::null_mut(), 0);

        let mut msg: MSG = std::mem::zeroed();
        while GetMessageW(&mut msg, ptr::null_mut(), 0, 0) > 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }

        if !kb_hook.is_null() {
            UnhookWindowsHookEx(kb_hook);
        }
        if !ms_hook.is_null() {
            UnhookWindowsHookEx(ms_hook);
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
        let is_up = msg == WM_KEYUP || msg == WM_SYSKEYUP;

        match vk {
            VK_LWIN | VK_RWIN => {
                if is_down {
                    WIN_DOWN.store(true, Ordering::Relaxed);
                } else if is_up {
                    WIN_DOWN.store(false, Ordering::Relaxed);
                }
            }
            VK_CONTROL | 0xA2 | 0xA3 => {
                if is_down {
                    CTRL_DOWN.store(true, Ordering::Relaxed);
                } else if is_up {
                    CTRL_DOWN.store(false, Ordering::Relaxed);
                }
            }
            VK_SHIFT | 0xA0 | 0xA1 => {
                if is_down {
                    SHIFT_DOWN.store(true, Ordering::Relaxed);
                } else if is_up {
                    SHIFT_DOWN.store(false, Ordering::Relaxed);
                }
            }
            VK_MENU | 0xA4 | 0xA5 => {
                if is_down {
                    ALT_DOWN.store(true, Ordering::Relaxed);
                } else if is_up {
                    ALT_DOWN.store(false, Ordering::Relaxed);
                }
            }
            _ => {}
        }

        if is_down {
            let cfg = config();
            let win = WIN_DOWN.load(Ordering::Relaxed) || is_vk_down(VK_LWIN) || is_vk_down(VK_RWIN);
            let ctrl = CTRL_DOWN.load(Ordering::Relaxed) || is_vk_down(VK_CONTROL);
            let shift = SHIFT_DOWN.load(Ordering::Relaxed) || is_vk_down(VK_SHIFT);
            let alt = ALT_DOWN.load(Ordering::Relaxed) || is_vk_down(VK_MENU);

            // Win + V (mask the Win key with unassigned VK 0xE8 so releasing Win never opens Start Menu!)
            if vk == VK_V && win && !ctrl && !alt && cfg.intercept_win_v.load(Ordering::Relaxed) {
                keybd_event(0xE8, 0, 0, 0);
                keybd_event(0xE8, 0, KEYEVENTF_KEYUP, 0);
                if let Some(tx) = HOOK_TX.get() {
                    emit(tx, AppEvent::ToggleDetailedWindow);
                }
                return 1;
            }

            // Ctrl + Shift + V
            if vk == VK_V && ctrl && shift && !win && !alt && cfg.custom_hotkey_enabled.load(Ordering::Relaxed) {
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

            // Quick 'C' copy when selection mode is active
            if vk == VK_C
                && !ctrl
                && !alt
                && !win
                && !shift
                && cfg.selection_c_copy_enabled.load(Ordering::Relaxed)
                && cfg.selection_mode.load(Ordering::Relaxed)
            {
                cfg.selection_mode.store(false, Ordering::Relaxed);
                if let Some(tx) = HOOK_TX.get() {
                    emit(tx, AppEvent::SelectionCCopy);
                }
                return 1;
            }

            // Escape cancels selection mode
            if vk == VK_ESCAPE && cfg.selection_mode.load(Ordering::Relaxed) {
                cfg.selection_mode.store(false, Ordering::Relaxed);
                if let Some(tx) = HOOK_TX.get() {
                    emit(tx, AppEvent::SelectionCancelled);
                }
            } else if cfg.selection_mode.load(Ordering::Relaxed)
                && !matches!(vk, VK_LWIN | VK_RWIN | VK_CONTROL | VK_SHIFT | VK_MENU | 0xA0..=0xA5)
            {
                cfg.selection_mode.store(false, Ordering::Relaxed);
                if let Some(tx) = HOOK_TX.get() {
                    emit(tx, AppEvent::SelectionCancelled);
                }
            }
        }
    }

    CallNextHookEx(ptr::null_mut(), code, wparam, lparam)
}

unsafe extern "system" fn mouse_proc(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code >= 0 && lparam != 0 {
        let cfg = config();
        if cfg.selection_c_copy_enabled.load(Ordering::Relaxed) {
            let ms = &*(lparam as *const MSLLHOOKSTRUCT);
            let POINT { x, y } = ms.pt;
            match wparam as u32 {
                WM_LBUTTONDOWN => {
                    MOUSE_DOWN_X.store(x, Ordering::Relaxed);
                    MOUSE_DOWN_Y.store(y, Ordering::Relaxed);
                    MOUSE_DOWN_MS.store(now_ms(), Ordering::Relaxed);
                }
                WM_LBUTTONUP => {
                    let dx = (x - MOUSE_DOWN_X.load(Ordering::Relaxed)).abs();
                    let dy = (y - MOUSE_DOWN_Y.load(Ordering::Relaxed)).abs();
                    let elapsed = now_ms().saturating_sub(MOUSE_DOWN_MS.load(Ordering::Relaxed));
                    if (dx >= 18 || dy >= 18) && elapsed >= 80 && elapsed <= 8000 {
                        cfg.selection_mode.store(true, Ordering::Relaxed);
                        if let Some(tx) = HOOK_TX.get() {
                            emit(tx, AppEvent::SelectionDetected { x, y });
                        }
                    } else if cfg.selection_mode.load(Ordering::Relaxed) {
                        cfg.selection_mode.store(false, Ordering::Relaxed);
                        if let Some(tx) = HOOK_TX.get() {
                            emit(tx, AppEvent::SelectionCancelled);
                        }
                    }
                }
                WM_RBUTTONDOWN | WM_MBUTTONDOWN => {
                    if cfg.selection_mode.load(Ordering::Relaxed) {
                        cfg.selection_mode.store(false, Ordering::Relaxed);
                        if let Some(tx) = HOOK_TX.get() {
                            emit(tx, AppEvent::SelectionCancelled);
                        }
                    }
                }
                _ => {}
            }
        }
    }
    CallNextHookEx(ptr::null_mut(), code, wparam, lparam)
}
