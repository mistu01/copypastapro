"""
CopyPasta - Main Application Entry Point
Next-generation Windows Clipboard Manager with 10-slot Pinning, 2FA TOTP Generator, and Floating Bar.
"""

import sys
import os
import time
import ctypes
from ctypes import wintypes
from typing import Optional

from PySide6.QtWidgets import (
    QApplication, QSystemTrayIcon, QMenu, QMessageBox
)
from PySide6.QtGui import QIcon, QPixmap, QImage, QPainter, QColor, QFont, QPen, QLinearGradient
from PySide6.QtCore import Qt, QPoint, QTimer

from app.database import Database
from app.paste_helper import PasteHelper
from app.totp_manager import TOTPManager
from app.image_helper import (
    is_image_file, save_image_from_file, save_image_from_qimage, format_file_size
)
from app.hotkey import HotkeyListener, configure_windows_clipboard_override
from app.ui.detailed_window import DetailedWindow
from app.ui.floating_bar import FloatingBar
from app.ui.selection_badge import SelectionCopyBadge
from app.ui.screenshot_overlay import ScreenshotOverlay


from app.icons import AppIcons
from app.version import APP_NAME, APP_VERSION, APP_MUTEX_NAME


def create_app_icon() -> QIcon:
    """Create the unified Neobrutalist CopyPasta brand icon."""
    return AppIcons.logo_icon()


def check_single_instance() -> Optional[wintypes.HANDLE]:
    """Ensure only one instance of Mistus Copy Pasta runs at a time using Windows Mutex."""
    kernel32 = ctypes.windll.kernel32
    ERROR_ALREADY_EXISTS = 183
    mutex = kernel32.CreateMutexW(None, False, APP_MUTEX_NAME)
    last_err = kernel32.GetLastError()
    if last_err == ERROR_ALREADY_EXISTS:
        return None
    return mutex


class CopyPastaApp:
    def __init__(self, qt_app: QApplication):
        self.app = qt_app
        self.app.setQuitOnLastWindowClosed(False)
        self.app_icon = create_app_icon()
        self.app.setWindowIcon(self.app_icon)

        # Core services
        self.db = Database()
        self.paste_helper = PasteHelper()

        # UI Components
        self.detailed_window = DetailedWindow(self.db, self.paste_helper)
        self.floating_bar = FloatingBar(self.db, self.paste_helper)
        self.selection_badge = SelectionCopyBadge()
        self.screenshot_overlay = ScreenshotOverlay(db=self.db)

        # Hotkey listener (Win+V, Ctrl+Shift+V, 'C' selection copy, and PrintScreen screenshot)
        self.hotkey_listener = HotkeyListener(
            intercept_win_v=self.db.get_bool_setting("intercept_win_v", True),
            custom_hotkey_enabled=self.db.get_bool_setting("custom_hotkey_enabled", True),
            selection_c_copy_enabled=self.db.get_bool_setting("selection_c_copy_enabled", True),
            screenshot_enabled=self.db.get_bool_setting("screenshot_enabled", True)
        )
        self.hotkey_listener.hotkey_triggered.connect(self._on_hotkey_triggered)
        self.hotkey_listener.selection_detected.connect(self._on_selection_detected)
        self.hotkey_listener.c_copy_triggered.connect(self._on_c_copy_triggered)
        self.hotkey_listener.selection_cancelled.connect(self._on_selection_cancelled)
        self.hotkey_listener.screenshot_triggered.connect(self._trigger_screenshot)
        self.hotkey_listener.start()

        # Selection Badge Signals
        self.selection_badge.copy_requested.connect(self._on_c_copy_triggered)
        self.selection_badge.dismissed.connect(lambda: self.hotkey_listener.set_selection_mode(False))

        # Screenshot Overlay Signals
        self.screenshot_overlay._external_clipboard_handler = True
        self.screenshot_overlay.screenshot_image_captured.connect(self._on_screenshot_image_captured)
        self.screenshot_overlay.screenshot_captured.connect(self._on_screenshot_captured)
        self.screenshot_overlay.screenshot_saved.connect(self._on_screenshot_saved)

        # Wire Signals
        self.floating_bar.set_screenshot_overlay_ref(self.screenshot_overlay)
        self.floating_bar.expand_requested.connect(self._on_expand_requested)
        self.floating_bar.item_clicked.connect(self._on_item_pasted_from_floating_bar)
        self.floating_bar.totp_cleared.connect(self._on_totp_cleared)
        self.floating_bar.screenshot_requested.connect(self._trigger_screenshot)
        self.floating_bar.minimized_to_tray.connect(self._on_bar_minimized_to_tray)
        self.detailed_window.screenshot_requested.connect(self._trigger_screenshot)
        self.detailed_window.settings_changed.connect(self._on_settings_changed)
        self.detailed_window.pinned_changed.connect(self.floating_bar.refresh_chips)
        self.floating_bar.pinned_changed.connect(self.detailed_window.refresh_clipboard_items)

        # Clipboard Monitor
        self._last_clip_text = ""
        self._last_clip_time = 0.0
        self._last_image_hash = ""
        self._last_image_time = 0.0
        self._last_image_source_path = ""
        self._last_image_source_time = 0.0
        self.clipboard = self.app.clipboard()
        self.clipboard.dataChanged.connect(self._on_clipboard_changed)

        # System Tray
        self._init_tray()

        # Show Floating Bar if enabled
        if self.db.get_bool_setting("floating_bar_enabled", True):
            self.floating_bar.show()
            self.floating_bar.ensure_topmost()

        # Ensure native Windows clipboard is restored if app quits or crashes
        self.app.aboutToQuit.connect(lambda: configure_windows_clipboard_override(disable_native=False))

    def _init_tray(self):
        self.tray = QSystemTrayIcon(self.app_icon, self.app)
        self.tray.setToolTip(f"{APP_NAME} - Windows Clipboard Manager & 2FA")

        self.tray_menu = QMenu()
        self.tray_menu.setStyleSheet("""
            QMenu {
                background-color: #121316;
                border: 2.5px solid #000000;
                border-bottom: 4px solid #000000;
                border-right: 4px solid #000000;
                border-radius: 8px;
                padding: 6px;
                color: #F8FAFC;
                font-weight: 700;
            }
            QMenu::item {
                padding: 6px 20px;
                border-radius: 4px;
                font-size: 12px;
                font-weight: 700;
            }
            QMenu::item:selected {
                background-color: #FFE600;
                color: #000000;
                font-weight: 800;
            }
            QMenu::separator {
                height: 2px;
                background-color: #000000;
                margin: 4px 6px;
            }
        """)

        act_open = self.tray_menu.addAction(AppIcons.clipboard(16, "#FFE600"), "Open Clipboard Manager (Win + V)")
        act_open.triggered.connect(self.toggle_detailed_window)

        act_screenshot = self.tray_menu.addAction(AppIcons.camera(16, "#38BDF8"), "Take Screenshot (PrtScn)")
        act_screenshot.triggered.connect(self._trigger_screenshot)

        self.act_toggle_bar = self.tray_menu.addAction(AppIcons.expand(16, "#00F59B"), "Show Desktop Bar / Island")
        self.act_toggle_bar.triggered.connect(self._toggle_floating_bar)

        act_add_2fa = self.tray_menu.addAction(AppIcons.shield_check(16, "#00F59B"), "Add 2FA Account...")
        act_add_2fa.triggered.connect(self._open_2fa_dialog)

        self.tray_menu.addSeparator()

        act_settings = self.tray_menu.addAction(AppIcons.settings(16, "#CBD5E1"), "Settings")
        act_settings.triggered.connect(self._open_settings)

        act_exit = self.tray_menu.addAction(AppIcons.close_cross(16, "#FF4757"), f"Exit {APP_NAME}")
        act_exit.triggered.connect(self.quit)

        self.tray_menu.aboutToShow.connect(self._update_tray_menu)
        self.tray.setContextMenu(self.tray_menu)
        self.tray.activated.connect(self._on_tray_activated)
        self._update_tray_menu()
        self.tray.show()

    def _trigger_screenshot(self):
        if self.detailed_window.isVisible():
            self.detailed_window.hide_window()
        self.screenshot_overlay.capture_screen()

    def _on_screenshot_captured(self, pixmap: QPixmap):
        self._on_screenshot_image_captured(pixmap.toImage())

    def _on_screenshot_image_captured(self, qimg: QImage):
        meta = save_image_from_qimage(qimg)
        if meta:
            img_hash = meta.get("hash", "")
            self._last_image_hash = img_hash
            self._last_image_time = time.time()
            copied = self.paste_helper.set_clipboard_image(meta["image_path"], qimg=qimg, image_hash=img_hash)
            self.db.add_image_item(meta)
            self.floating_bar.refresh_chips()
            if self.detailed_window.isVisible():
                self.detailed_window.refresh_clipboard_items()
        if not meta:
            message = "Couldn't save the screenshot."
        elif not copied:
            message = "Screenshot saved to history. Couldn't copy it to the clipboard."
        else:
            message = "📸 Screenshot copied to clipboard & history!"
        self.detailed_window.toast.show_message(message)

    def _on_screenshot_saved(self, filepath: str):
        meta = save_image_from_file(filepath)
        if meta:
            self._last_image_hash = meta.get("hash", "")
            self.db.add_image_item(meta)
            self.floating_bar.refresh_chips()
            if self.detailed_window.isVisible():
                self.detailed_window.refresh_clipboard_items()
        self.detailed_window.toast.show_message(f"💾 Saved screenshot: {os.path.basename(filepath)}")

    def _on_tray_activated(self, reason):
        if reason in (QSystemTrayIcon.DoubleClick, QSystemTrayIcon.Trigger):
            bar_enabled = self.db.get_bool_setting("floating_bar_enabled", True)
            if not bar_enabled or not self.floating_bar.isVisible():
                self.restore_floating_bar()
            else:
                self.toggle_detailed_window()

    def restore_floating_bar(self):
        self.db.set_setting("floating_bar_enabled", "true")
        self.floating_bar.update_opacity()
        self.floating_bar.refresh_chips()
        self.floating_bar._ensure_within_screen()
        self.floating_bar.show()
        self.floating_bar.ensure_topmost()
        self.floating_bar.raise_()
        self._update_tray_menu()

    def _on_item_pasted_from_floating_bar(self, content: str):
        if self.detailed_window.isVisible():
            self.detailed_window.refresh_clipboard_items()

    def _on_hotkey_triggered(self, key_name: str):
        self.toggle_detailed_window()

    def toggle_detailed_window(self):
        if self.detailed_window.isVisible() and self.detailed_window.isActiveWindow():
            self.detailed_window.hide_window()
        else:
            self.detailed_window.show_flyout()

    def _on_expand_requested(self):
        # Position flyout conveniently right next to floating bar
        bar_pos = self.floating_bar.pos()
        screen = QApplication.primaryScreen().availableGeometry()
        
        target_x = bar_pos.x()
        target_y = bar_pos.y() - self.detailed_window.height() - 10
        if target_y < screen.top():
            target_y = bar_pos.y() + self.floating_bar.height() + 10

        self.detailed_window.show_flyout(QPoint(target_x, target_y))

    def _on_clipboard_changed(self):
        try:
            mime = self.clipboard.mimeData()
            if not mime:
                return

            now = time.time()
            last_paste_time = getattr(self.paste_helper, "last_paste_time", 0.0)
            is_recent_internal_paste = (now - last_paste_time) < 1.0

            # 1. Check for Image File URLs (e.g. copied from Windows File Explorer)
            if mime.hasUrls():
                for url in mime.urls():
                    local_path = url.toLocalFile()
                    if local_path and is_image_file(local_path):
                        if is_recent_internal_paste and getattr(self.paste_helper, "last_copied_image_path", None) == local_path:
                            return
                        if local_path == self._last_image_source_path and (now - getattr(self, "_last_image_source_time", 0.0)) < 0.4:
                            return
                        self._last_image_source_path = local_path
                        self._last_image_source_time = now
                        meta = save_image_from_file(local_path)
                        if meta:
                            self._last_image_hash = meta.get("hash", "")
                            self._last_image_time = now
                            self.db.add_image_item(meta)
                            self.floating_bar.refresh_chips()
                            if self.detailed_window.isVisible():
                                self.detailed_window.refresh_clipboard_items()
                        return

            # 2. Check for Direct Image Data in Clipboard (Screenshots, browser image copy, paint, etc.)
            if mime.hasImage():
                qimg = self.clipboard.image()
                if not qimg.isNull() and qimg.width() > 0 and qimg.height() > 0:
                    meta = save_image_from_qimage(qimg)
                    if meta:
                        img_hash = meta.get("hash", "")
                        if is_recent_internal_paste and getattr(self.paste_helper, "last_copied_image_hash", None) == img_hash:
                            return
                        if img_hash == self._last_image_hash and (now - getattr(self, "_last_image_time", 0.0)) < 0.4:
                            return
                        self._last_image_hash = img_hash
                        self._last_image_time = now
                        self.db.add_image_item(meta)
                        self.floating_bar.refresh_chips()
                        if self.detailed_window.isVisible():
                            self.detailed_window.refresh_clipboard_items()
                    return

            # 3. Text clipping
            text = self.clipboard.text()
            if not text or not text.strip():
                return
            if is_recent_internal_paste and text == getattr(self.paste_helper, "last_copied_text", None):
                return
            if text == self._last_clip_text and (now - getattr(self, "_last_clip_time", 0.0)) < 0.4:
                return

            self._last_clip_text = text
            self._last_clip_time = now
            self.db.add_clipboard_item(text)

            # Auto-detect if copied text is a 2FA secret key or otpauth:// URI
            detected = TOTPManager.detect_totp_key(text)
            if detected:
                self.db.set_active_totp(
                    detected["secret"],
                    detected.get("issuer", "Auto-Detected"),
                    detected.get("account_name", "Live Key")
                )
                try:
                    _, formatted, rem, _ = TOTPManager.generate_code(detected["secret"])
                    self.detailed_window.toast.show_message(
                        f"🔑 2FA Key Auto-Detected! Code: {formatted} ({rem}s)"
                    )
                except Exception:
                    pass
                if self.detailed_window.isVisible():
                    self.detailed_window.refresh_totp_accounts()

            self.floating_bar.refresh_chips()
            if self.detailed_window.isVisible():
                self.detailed_window.refresh_clipboard_items()
        except Exception as e:
            print(f"[Clipboard] Error reading clipboard: {e}")

    def _on_selection_detected(self, x: int, y: int):
        if not self.db.get_bool_setting("selection_c_copy_enabled", True):
            return
        pos = QPoint(x, y)
        if self.floating_bar.isVisible() and self.floating_bar.frameGeometry().contains(pos):
            return
        if self.detailed_window.isVisible() and self.detailed_window.frameGeometry().contains(pos):
            return
        if self.selection_badge.isVisible() and self.selection_badge.frameGeometry().contains(pos):
            return

        self.hotkey_listener.set_selection_mode(True)
        self.selection_badge.show_at(x, y)

    def _on_c_copy_triggered(self):
        self.paste_helper.copy_selection()
        self.selection_badge.on_copy_success()
        self.hotkey_listener.set_selection_mode(False)

    def _on_selection_cancelled(self):
        self.hotkey_listener.set_selection_mode(False)
        self.selection_badge.hide_badge()

    def _on_totp_cleared(self):
        if self.detailed_window.isVisible():
            self.detailed_window.refresh_totp_accounts()

    def _on_settings_changed(self):
        # Update hotkey listener
        self.hotkey_listener.update_settings(
            intercept_win_v=self.db.get_bool_setting("intercept_win_v", True),
            custom_hotkey_enabled=self.db.get_bool_setting("custom_hotkey_enabled", True),
            selection_c_copy_enabled=self.db.get_bool_setting("selection_c_copy_enabled", True),
            screenshot_enabled=self.db.get_bool_setting("screenshot_enabled", True)
        )
        if not self.db.get_bool_setting("selection_c_copy_enabled", True):
            self.hotkey_listener.set_selection_mode(False)
            self.selection_badge.hide_badge()

        # Update floating bar
        bar_enabled = self.db.get_bool_setting("floating_bar_enabled", True)
        if bar_enabled:
            self.floating_bar.update_opacity()
            self.floating_bar.refresh_chips()
            self.floating_bar._ensure_within_screen()
            self.floating_bar.show()
            self.floating_bar.ensure_topmost()
            self.floating_bar.raise_()
        else:
            self.floating_bar.hide()
        self._update_tray_menu()

    def _update_tray_menu(self):
        if not hasattr(self, "act_toggle_bar") or not self.act_toggle_bar:
            return
        bar_enabled = self.db.get_bool_setting("floating_bar_enabled", True)
        if bar_enabled and self.floating_bar.isVisible():
            self.act_toggle_bar.setText("Minimize Desktop Bar to Tray")
            self.act_toggle_bar.setIcon(AppIcons.minimize(16, "#94a3b8"))
        else:
            self.act_toggle_bar.setText("Show Desktop Bar / Island")
            self.act_toggle_bar.setIcon(AppIcons.expand(16, "#00f59b"))

    def _on_bar_minimized_to_tray(self):
        self._update_tray_menu()
        if hasattr(self, "tray") and self.tray.isVisible():
            self.tray.showMessage(
                APP_NAME,
                "Desktop island minimized to system tray.\nClick tray icon or use tray menu to restore.",
                QSystemTrayIcon.Information,
                2500,
            )

    def _toggle_floating_bar(self):
        cur = self.db.get_bool_setting("floating_bar_enabled", True)
        if not cur or not self.floating_bar.isVisible():
            self.restore_floating_bar()
        else:
            self.db.set_setting("floating_bar_enabled", "false")
            self.floating_bar.hide()
            self._update_tray_menu()

    def _open_2fa_dialog(self):
        self.detailed_window.show_flyout()
        self.detailed_window._switch_tab(2)
        self.detailed_window._show_add_totp_dialog()

    def _open_settings(self):
        self.detailed_window.show_flyout()
        self.detailed_window._switch_tab(3)

    def quit(self):
        try:
            configure_windows_clipboard_override(disable_native=False)
        except Exception:
            pass
        self.hotkey_listener.stop()
        self.selection_badge.hide()
        self.screenshot_overlay.close()
        self.tray.hide()
        self.app.quit()


def main():
    # Enable High DPI scaling
    os.environ["QT_AUTO_SCREEN_SCALE_FACTOR"] = "1"

    app = QApplication(sys.argv)
    app.setApplicationName(APP_NAME)
    app.setApplicationVersion(APP_VERSION)
    app.setOrganizationName("Mistus")

    # Single instance check
    mutex = check_single_instance()
    if not mutex:
        # Another instance is already running
        QMessageBox.information(
            None,
            APP_NAME,
            f"{APP_NAME} is already running in the system tray!\nPress Win + V or check your taskbar tray."
        )
        sys.exit(0)

    manager = CopyPastaApp(app)
    sys.exit(app.exec())


if __name__ == "__main__":
    main()
