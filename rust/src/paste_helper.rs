//! Foreground window tracker and reliable simulated Ctrl+V / Ctrl+C injector.

use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};
use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::System::Threading::{AttachThreadInput, GetCurrentThreadId};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    keybd_event, GetAsyncKeyState, MapVirtualKeyW, KEYEVENTF_KEYUP, MAPVK_VK_TO_VSC, VK_C,
    VK_CONTROL, VK_LWIN, VK_MENU, VK_RWIN, VK_SHIFT, VK_V,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    AllowSetForegroundWindow, BringWindowToTop, GetForegroundWindow, GetWindowThreadProcessId,
    IsIconic, IsWindow, SetForegroundWindow, ShowWindow, SW_RESTORE,
};

#[derive(Clone)]
pub struct PasteHelper {
    inner: Arc<Mutex<PasteState>>,
    paste_lock: Arc<Mutex<()>>,
    our_pid: u32,
}

struct PasteState {
    last_foreground_hwnd: usize,
    pub last_copied_text: Option<String>,
    pub last_copied_image_hash: Option<String>,
    pub last_copied_image_path: Option<String>,
    pub last_paste_time: Option<Instant>,
}

impl PasteHelper {
    pub fn new() -> Self {
        let our_pid = std::process::id();
        let helper = Self {
            inner: Arc::new(Mutex::new(PasteState {
                last_foreground_hwnd: 0,
                last_copied_text: None,
                last_copied_image_hash: None,
                last_copied_image_path: None,
                last_paste_time: None,
            })),
            paste_lock: Arc::new(Mutex::new(())),
            our_pid,
        };
        helper.start_tracker();
        helper
    }

    fn start_tracker(&self) {
        let inner = self.inner.clone();
        let our_pid = self.our_pid;
        thread::spawn(move || loop {
            unsafe {
                let hwnd = GetForegroundWindow();
                if !hwnd.is_null() && IsWindow(hwnd) != 0 {
                    let mut pid: u32 = 0;
                    GetWindowThreadProcessId(hwnd, &mut pid);
                    if pid != 0 && pid != our_pid {
                        if let Ok(mut st) = inner.lock() {
                            st.last_foreground_hwnd = hwnd as usize;
                        }
                    }
                }
            }
            thread::sleep(Duration::from_millis(120));
        });
    }

    pub fn record_internal_text(&self, text: &str) {
        if let Ok(mut st) = self.inner.lock() {
            st.last_copied_text = Some(text.to_string());
            st.last_paste_time = Some(Instant::now());
        }
    }

    pub fn record_internal_image(&self, hash: Option<&str>, path: Option<&str>) {
        if let Ok(mut st) = self.inner.lock() {
            st.last_copied_image_hash = hash.map(|s| s.to_string());
            st.last_copied_image_path = path.map(|s| s.to_string());
            st.last_paste_time = Some(Instant::now());
        }
    }

    pub fn is_recent_internal_paste(&self, max_age: Duration) -> bool {
        self.inner
            .lock()
            .ok()
            .and_then(|st| st.last_paste_time)
            .map(|t| t.elapsed() < max_age)
            .unwrap_or(false)
    }

    pub fn last_copied_text(&self) -> Option<String> {
        self.inner.lock().ok().and_then(|st| st.last_copied_text.clone())
    }

    pub fn last_copied_image_hash(&self) -> Option<String> {
        self.inner
            .lock()
            .ok()
            .and_then(|st| st.last_copied_image_hash.clone())
    }

    pub fn last_copied_image_path(&self) -> Option<String> {
        self.inner
            .lock()
            .ok()
            .and_then(|st| st.last_copied_image_path.clone())
    }

    pub fn capture_foreground_window(&self) -> usize {
        unsafe {
            let hwnd = GetForegroundWindow();
            if !hwnd.is_null() && IsWindow(hwnd) != 0 {
                let mut pid: u32 = 0;
                GetWindowThreadProcessId(hwnd, &mut pid);
                if pid != 0 && pid != self.our_pid {
                    let h = hwnd as usize;
                    if let Ok(mut st) = self.inner.lock() {
                        st.last_foreground_hwnd = h;
                    }
                    return h;
                }
            }
        }
        self.inner
            .lock()
            .ok()
            .map(|st| st.last_foreground_hwnd)
            .unwrap_or(0)
    }

    pub fn restore_focus_and_paste(&self, target_hwnd: Option<usize>) {
        let hwnd_to_restore = target_hwnd.unwrap_or_else(|| {
            self.inner
                .lock()
                .ok()
                .map(|st| st.last_foreground_hwnd)
                .unwrap_or(0)
        });
        let paste_lock = self.paste_lock.clone();
        thread::spawn(move || {
            let _guard = paste_lock.lock();
            thread::sleep(Duration::from_millis(25));
            unsafe {
                let current_fore = GetForegroundWindow() as usize;
                let hwnd = if hwnd_to_restore != 0 {
                    hwnd_to_restore
                } else {
                    current_fore
                };
                if hwnd != 0 {
                    let target = hwnd as HWND;
                    if IsWindow(target) == 0 {
                        return;
                    }
                    if current_fore != hwnd {
                        force_window_to_foreground(target);
                        let deadline = Instant::now() + Duration::from_millis(350);
                        while GetForegroundWindow() as usize != hwnd {
                            if Instant::now() >= deadline {
                                return;
                            }
                            thread::sleep(Duration::from_millis(10));
                        }
                    }
                }
                simulate_ctrl_chord(VK_V);
            }
        });
    }

    pub fn copy_selection_async(&self) {
        thread::spawn(|| unsafe {
            simulate_ctrl_chord(VK_C);
        });
    }
}

unsafe fn force_window_to_foreground(target: HWND) {
    if target.is_null() || IsWindow(target) == 0 {
        return;
    }
    let fore = GetForegroundWindow();
    if fore == target {
        return;
    }
    if IsIconic(target) != 0 {
        ShowWindow(target, SW_RESTORE);
    }

    let cur_thread = GetCurrentThreadId();
    let fore_thread = if !fore.is_null() {
        GetWindowThreadProcessId(fore, std::ptr::null_mut())
    } else {
        0
    };
    let target_thread = GetWindowThreadProcessId(target, std::ptr::null_mut());

    let fore_attached =
        fore_thread != 0 && fore_thread != cur_thread && AttachThreadInput(cur_thread, fore_thread, 1) != 0;
    let target_attached = target_thread != 0
        && target_thread != cur_thread
        && AttachThreadInput(cur_thread, target_thread, 1) != 0;

    AllowSetForegroundWindow(u32::MAX);
    BringWindowToTop(target);
    SetForegroundWindow(target);

    if target_attached {
        AttachThreadInput(cur_thread, target_thread, 0);
    }
    if fore_attached {
        AttachThreadInput(cur_thread, fore_thread, 0);
    }
}

unsafe fn simulate_ctrl_chord(vk_key: u16) {
    // Release modifier keys if physically held down
    for vk in [VK_LWIN, VK_RWIN, VK_SHIFT, VK_MENU] {
        if (GetAsyncKeyState(vk as i32) as u16) & 0x8000 != 0 {
            keybd_event(vk as u8, 0, KEYEVENTF_KEYUP, 0);
        }
    }
    thread::sleep(Duration::from_millis(5));

    let scan_ctrl = MapVirtualKeyW(VK_CONTROL as u32, MAPVK_VK_TO_VSC) as u8;
    let scan_key = MapVirtualKeyW(vk_key as u32, MAPVK_VK_TO_VSC) as u8;

    keybd_event(VK_CONTROL as u8, scan_ctrl, 0, 0);
    thread::sleep(Duration::from_millis(8));
    keybd_event(vk_key as u8, scan_key, 0, 0);
    thread::sleep(Duration::from_millis(12));
    keybd_event(vk_key as u8, scan_key, KEYEVENTF_KEYUP, 0);
    thread::sleep(Duration::from_millis(8));
    keybd_event(VK_CONTROL as u8, scan_ctrl, KEYEVENTF_KEYUP, 0);
}
