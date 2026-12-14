import json
import tempfile
import unittest
from pathlib import Path
from unittest.mock import Mock, patch

from PySide6.QtCore import Qt
from PySide6.QtGui import QImage
from PySide6.QtTest import QTest
from PySide6.QtWidgets import QApplication, QTextEdit

from main import CopyPastaApp, Database, DetailedWindow, FloatingBar, PasteHelper


class ImageReceiver(QTextEdit):
    def insertFromMimeData(self, data):
        self.received.append(data.imageData())


class ImagePasteTests(unittest.TestCase):
    routes = (DetailedWindow._select_and_paste, FloatingBar._on_chip_clicked)

    @classmethod
    def setUpClass(cls):
        cls.app = QApplication(["test", "-platform", "offscreen"])

    def setUp(self):
        folder = self.enterContext(tempfile.TemporaryDirectory())
        for module in ("app.image_helper", "app.database"):
            self.enterContext(patch(module + ".get_media_dir", return_value=folder))
        self.enterContext(patch("app.paste_helper.HAS_WIN32", False))
        self.enterContext(patch("app.ui.floating_bar.QToolTip"))
        self.clip = self.app.clipboard()
        self.addCleanup(self.clip.clear)
        self.clip.setText("previous")
        self.receiver = ImageReceiver()
        self.receiver.received = []
        with patch("app.paste_helper.threading.Thread"):
            helper = PasteHelper()
        helper.restore_focus_and_paste = self.ctrl_v
        self.ui = Mock(paste_helper=helper, db=Database(":memory:"), keep_open=False)
        self.ui.clipboard = self.clip
        self.ui._last_image_source_path = ""
        self.ui._last_image_hash = ""
        self.image = QImage(3840, 2160, QImage.Format_RGB32)
        self.image.fill(Qt.red)
        self.path = Path(folder) / "original.png"
        self.assertTrue(self.image.save(str(self.path)))

    def ctrl_v(self, target=None):
        QTest.keyClick(self.receiver, Qt.Key_V, Qt.ControlModifier)

    def select(self, route, **meta):
        route(self.ui, dict(id=1, content_type="image", content=json.dumps(meta)))

    def test_screenshot_and_both_history_routes_support_repeat_ctrl_v(self):
        CopyPastaApp._on_screenshot_image_captured(self.ui, self.image)
        self.ctrl_v()
        self.ui._get_max_pinned_slots.return_value = 10
        self.ui._select_and_paste = DetailedWindow._select_and_paste.__get__(self.ui)
        self.ui._on_chip_clicked = FloatingBar._on_chip_clicked.__get__(self.ui)
        card = DetailedWindow._build_item_card(self.ui, self.ui.db.get_history()[0])
        chip = FloatingBar._build_chip_button(self.ui, self.ui.db.get_floating_bar_items()[0])
        for widget in (card, chip):
            self.clip.setText("previous")
            QTest.mouseClick(widget, Qt.LeftButton)
            self.assertTrue(self.clip.mimeData().hasUrls())
            self.assertEqual(QImage.fromData(self.clip.mimeData().data("image/png")), self.image)
            self.ctrl_v()
        self.assertEqual(self.receiver.received, [self.image] * 5)

    def test_missing_cache_uses_source(self):
        for route in self.routes:
            self.select(route, image_path="missing.png", source_path=str(self.path))
        self.assertEqual(self.receiver.received, [self.image] * 2)

    def test_missing_image_does_not_paste_old_clipboard(self):
        for route in self.routes:
            self.select(route, image_path="missing.png")
        self.assertEqual(self.receiver.received, [])

    def test_copy_only_leaves_image_ready_for_manual_ctrl_v(self):
        self.ui.db.set_setting("auto_paste_on_select", "false")
        for route in self.routes:
            self.clip.setText("previous")
            self.select(route, image_path=str(self.path))
            self.ctrl_v()
        self.assertEqual(self.receiver.received, [self.image] * 2)

    def test_wait_for_target_before_sending_ctrl_v(self):
        helper = self.ui.paste_helper
        for windows, expected in [([1, 1, 2], [17, 86, 86, 17]), ([1], [])]:
            with self.subTest(windows=windows), patch("app.paste_helper.HAS_WIN32", True), \
                    patch("app.paste_helper.win32gui.IsWindow", return_value=True), \
                    patch("app.paste_helper.user32") as api, \
                    patch.object(helper, "_force_window_to_foreground"):
                api.GetForegroundWindow.side_effect = lambda: windows.pop(0) if len(windows) > 1 else windows[0]
                api.GetAsyncKeyState.return_value = 0
                helper._do_restore_and_paste(2)
                self.assertEqual([event.args[0] for event in api.keybd_event.call_args_list], expected)
                if expected:
                    self.assertEqual(windows, [2])

    def test_original_file_url_does_not_reenter_history(self):
        cached = self.path.with_name("cached.png")
        cached.write_bytes(self.path.read_bytes())
        handler = lambda: CopyPastaApp._on_clipboard_changed(self.ui)
        self.clip.dataChanged.connect(handler)
        self.addCleanup(self.clip.dataChanged.disconnect, handler)
        for route in self.routes:
            self.select(route, image_path=str(cached), source_path=str(self.path))
        self.assertEqual(self.ui.db.get_history_count(), 0)
