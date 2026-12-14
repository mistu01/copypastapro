"""
Active foreground window tracker and reliable simulated paste injector.
Continuously tracks the user's active application window and directly inserts
text into whatever input field was selected.
"""

import time
import os
import json
import threading
import ctypes
from typing import Optional, Any

try:
    import win32gui
    import win32process
    import win32clipboard
    import win32con
    HAS_WIN32 = True
except ImportError:
    HAS_WIN32 = False

user32 = ctypes.windll.user32
kernel32 = ctypes.windll.kernel32

VK_LWIN = 0x5B
VK_RWIN = 0x5C
VK_CONTROL = 0x11
VK_SHIFT = 0x10
VK_MENU = 0x12  # Alt
VK_V = 0x56
KEYEVENTF_KEYUP = 0x0002
SW_RESTORE = 9
SW_SHOW = 5


class PasteHelper:
    def __init__(self):
        self.last_foreground_hwnd: Optional[int] = None
        self.last_copied_text: Optional[str] = None
        self.last_copied_image_path: Optional[str] = None
        self.last_copied_image_hash: Optional[str] = None
        self.last_paste_time: float = 0.0
        self.our_pid = os.getpid()
        self._running = True
        self._paste_lock = threading.Lock()
        self._tracker_thread = threading.Thread(target=self._track_foreground, daemon=True)
        self._tracker_thread.start()

    def _track_foreground(self):
        """Continuously monitor active foreground window in background."""
        while self._running:
            try:
                if HAS_WIN32:
                    hwnd = win32gui.GetForegroundWindow()
                    if hwnd and win32gui.IsWindow(hwnd):
                        _, pid = win32process.GetWindowThreadProcessId(hwnd)
                        # Only record external windows (not our own)
                        if pid != self.our_pid:
                            self.last_foreground_hwnd = hwnd
            except Exception:
                pass
            time.sleep(0.12)

    def capture_foreground_window(self) -> Optional[int]:
        """Explicit snapshot of current external foreground window."""
        if HAS_WIN32:
            try:
                hwnd = win32gui.GetForegroundWindow()
                if hwnd and win32gui.IsWindow(hwnd):
                    _, pid = win32process.GetWindowThreadProcessId(hwnd)
                    if pid != self.our_pid:
                        self.last_foreground_hwnd = hwnd
                        return hwnd
            except Exception:
                pass
        return self.last_foreground_hwnd

    def set_clipboard_text(self, text: str):
        """
        Set clipboard text safely. Uses Qt clipboard when available,
        or Win32 direct API as fallback without racing or clearing.
        """
        self.last_copied_text = text
        self.last_paste_time = time.time()

        # 1. Update via Qt clipboard if available
        try:
            from PySide6.QtWidgets import QApplication
            from PySide6.QtGui import QClipboard
            app = QApplication.instance()
            if app:
                clip = app.clipboard()
                if clip:
                    clip.setText(text, QClipboard.Clipboard)
                    return
        except Exception:
            pass

        # 2. Update via Win32 direct API fallback
        if HAS_WIN32:
            for _ in range(5):
                try:
                    win32clipboard.OpenClipboard()
                    win32clipboard.EmptyClipboard()
                    win32clipboard.SetClipboardText(text, win32con.CF_UNICODETEXT)
                    win32clipboard.CloseClipboard()
                    break
                except Exception:
                    time.sleep(0.01)

    def copy_history_image(self, content: str) -> bool:
        try:
            meta = json.loads(content)
            if not isinstance(meta, dict):
                return False
            return self.set_clipboard_image(
                meta.get("image_path", ""), meta.get("source_path"), image_hash=meta.get("hash")
            )
        except (ValueError, TypeError):
            return False

    def set_clipboard_image(
        self,
        image_path: str,
        source_path: Optional[str] = None,
        qimg: Optional[Any] = None,
        image_hash: Optional[str] = None,
    ) -> bool:
        """
        Set clipboard image safely in all standard Windows formats:
        1. Native QImage (Windows CF_DIB / CF_DIBV5 for Paint, Office, Photoshop)
        2. Raw "image/png" MIME payload for modern apps (Discord, Slack, Browsers, WhatsApp)
        3. File URL for Windows File Explorer and file drops
        """
        try:
            from PySide6.QtWidgets import QApplication
            from PySide6.QtGui import QClipboard, QImage
            from PySide6.QtCore import QMimeData, QByteArray, QBuffer, QIODevice, QUrl

            app = QApplication.instance()
            if not app:
                return False
            clip = app.clipboard()

            if qimg is None or qimg.isNull():
                for path in (image_path, source_path):
                    if path and os.path.isfile(path):
                        qimg = QImage(path)
                        if not qimg.isNull():
                            image_path = path
                            break
                else:
                    return False

            # Normalize away premultiplied alpha so CF_DIB / CF_DIBV5 renders cleanly in all apps
            if qimg.format() == QImage.Format_ARGB32_Premultiplied:
                qimg = qimg.convertToFormat(
                    QImage.Format_ARGB32 if qimg.hasAlphaChannel() else QImage.Format_RGB32
                )

            mime_data = QMimeData()

            # 1. Native Image (CF_DIB, CF_DIBV5)
            mime_data.setImageData(qimg)

            # 2. image/png raw payload for modern apps (reuse cached PNG bytes when available)
            ba = None
            if image_path and image_path.lower().endswith(".png") and os.path.isfile(image_path):
                try:
                    with open(image_path, "rb") as f:
                        png_bytes = f.read()
                    if png_bytes:
                        ba = QByteArray(png_bytes)
                except Exception:
                    ba = None

            if ba is None:
                ba = QByteArray()
                buf = QBuffer(ba)
                buf.open(QIODevice.WriteOnly)
                if not qimg.save(buf, "PNG"):
                    return False
                buf.close()
            mime_data.setData("image/png", ba)

            # 3. File URL if source or cached file exists (allows pasting as file in Explorer)
            target_file = source_path if source_path and os.path.isfile(source_path) else image_path
            url = QUrl.fromLocalFile(target_file) if target_file and os.path.isfile(target_file) else None
            if url:
                mime_data.setUrls([url])

            # Wait briefly if another app has the Windows clipboard open before OleSetClipboard
            if HAS_WIN32:
                for _ in range(5):
                    try:
                        win32clipboard.OpenClipboard()
                        win32clipboard.CloseClipboard()
                        break
                    except Exception:
                        time.sleep(0.01)

            # dataChanged can run synchronously. Match the URL Qt actually publishes,
            # including its normalized Windows separators, before notifying listeners.
            self.last_copied_image_path = url.toLocalFile() if url else None
            self.last_copied_image_hash = image_hash
            self.last_paste_time = time.time()
            clip.setMimeData(mime_data, QClipboard.Clipboard)
            # Don't dispatch nested UI events while the clicked card is still active.
            return clip.ownsClipboard() or clip.mimeData() is mime_data
        except Exception as e:
            print(f"[PasteHelper] Error setting clipboard image: {e}")
            return False

    def restore_focus_and_paste(self, target_hwnd: Optional[int] = None):
        """
        Restore focus to the target window with the selected input field
        and directly insert text via Ctrl+V.
        """
        hwnd_to_restore = target_hwnd or self.last_foreground_hwnd
        threading.Thread(
            target=self._do_restore_and_paste,
            args=(hwnd_to_restore,),
            daemon=True
        ).start()

    def _do_restore_and_paste(self, target_hwnd: Optional[int]):
        with self._paste_lock:
            # Brief pause to allow the flyout to finish hiding if called from DetailedWindow
            time.sleep(0.025)

            current_fore = user32.GetForegroundWindow()
            hwnd_to_use = target_hwnd or current_fore or self.last_foreground_hwnd

            # Only bring to foreground if target is not already the foreground window
            if hwnd_to_use and HAS_WIN32:
                if not win32gui.IsWindow(hwnd_to_use):
                    return
                if current_fore != hwnd_to_use:
                    self._force_window_to_foreground(hwnd_to_use)
                    # Activation is asynchronous. Never paste into the wrong app
                    # when the target is slow to activate or Windows denies focus.
                    deadline = time.monotonic() + 0.35
                    while user32.GetForegroundWindow() != hwnd_to_use:
                        if time.monotonic() >= deadline:
                            return
                        time.sleep(0.01)

            # Send simulated Ctrl+V with hardware scan codes
            self._simulate_ctrl_v()

    def _force_window_to_foreground(self, target_hwnd: int):
        """
        Clean Win32 foreground activation that preserves input cursor focus.
        Safely detaches thread input in finally block to prevent OS-level hangs.
        """
        try:
            if not target_hwnd or not win32gui.IsWindow(target_hwnd):
                return

            fore_hwnd = user32.GetForegroundWindow()
            if fore_hwnd == target_hwnd:
                return

            if user32.IsIconic(target_hwnd):
                user32.ShowWindow(target_hwnd, SW_RESTORE)

            cur_thread = kernel32.GetCurrentThreadId()
            fore_thread = user32.GetWindowThreadProcessId(fore_hwnd, None) if fore_hwnd else 0
            target_thread = user32.GetWindowThreadProcessId(target_hwnd, None)

            fore_attached = False
            target_attached = False
            try:
                # Temporarily attach thread inputs to gain foreground permission cleanly
                if fore_thread and fore_thread != cur_thread:
                    fore_attached = bool(user32.AttachThreadInput(cur_thread, fore_thread, True))
                if target_thread and target_thread != cur_thread:
                    target_attached = bool(user32.AttachThreadInput(cur_thread, target_thread, True))

                user32.AllowSetForegroundWindow(-1)
                user32.BringWindowToTop(target_hwnd)
                user32.SetForegroundWindow(target_hwnd)
            finally:
                # Always safely detach thread inputs in all cases
                if target_attached:
                    user32.AttachThreadInput(cur_thread, target_thread, False)
                if fore_attached:
                    user32.AttachThreadInput(cur_thread, fore_thread, False)
        except Exception as e:
            print(f"[PasteHelper] Error forcing foreground: {e}")

    def _simulate_ctrl_v(self):
        """Send simulated Ctrl+V keystroke with OEM hardware scan codes into input field."""
        try:
            # Release modifier keys ONLY if they are physically held down
            for vk in (VK_LWIN, VK_RWIN, VK_SHIFT, VK_MENU):
                if user32.GetAsyncKeyState(vk) & 0x8000:
                    user32.keybd_event(vk, 0, KEYEVENTF_KEYUP, 0)

            time.sleep(0.005)

            scan_ctrl = user32.MapVirtualKeyW(VK_CONTROL, 0)
            scan_v = user32.MapVirtualKeyW(VK_V, 0)

            try:
                # Press Ctrl
                user32.keybd_event(VK_CONTROL, scan_ctrl, 0, 0)
                time.sleep(0.008)

                # Press V
                user32.keybd_event(VK_V, scan_v, 0, 0)
                time.sleep(0.012)

                # Release V
                user32.keybd_event(VK_V, scan_v, KEYEVENTF_KEYUP, 0)
                time.sleep(0.008)
            finally:
                # Guarantee Ctrl is ALWAYS released to prevent stuck modifier keys!
                user32.keybd_event(VK_CONTROL, scan_ctrl, KEYEVENTF_KEYUP, 0)
        except Exception as e:
            print(f"[PasteHelper] Error simulating Ctrl+V: {e}")

    def copy_selection(self):
        """Send simulated Ctrl+C keystroke with OEM hardware scan codes to copy active selection."""
        try:
            # Release modifier keys ONLY if they are physically held down
            for vk in (VK_LWIN, VK_RWIN, VK_SHIFT, VK_MENU):
                if user32.GetAsyncKeyState(vk) & 0x8000:
                    user32.keybd_event(vk, 0, KEYEVENTF_KEYUP, 0)

            time.sleep(0.005)

            scan_ctrl = user32.MapVirtualKeyW(VK_CONTROL, 0)
            VK_C = 0x43
            scan_c = user32.MapVirtualKeyW(VK_C, 0)

            try:
                # Press Ctrl
                user32.keybd_event(VK_CONTROL, scan_ctrl, 0, 0)
                time.sleep(0.008)

                # Press C
                user32.keybd_event(VK_C, scan_c, 0, 0)
                time.sleep(0.012)

                # Release C
                user32.keybd_event(VK_C, scan_c, KEYEVENTF_KEYUP, 0)
                time.sleep(0.008)
            finally:
                # Guarantee Ctrl is ALWAYS released!
                user32.keybd_event(VK_CONTROL, scan_ctrl, KEYEVENTF_KEYUP, 0)
        except Exception as e:
            print(f"[PasteHelper] Error copying selection: {e}")
