r"""Run with .venv\Scripts\python.exe -m unittest discover -s tests on Windows."""
import runpy
import subprocess
import tempfile
import threading
import unittest
from pathlib import Path
from unittest.mock import patch

from werkzeug.serving import make_server


ROOT = Path(__file__).resolve().parents[1]
BRIDGE = runpy.run_path(str(ROOT / "lumacue.pyw"))
APP = BRIDGE["app"]


@APP.route("/test")
def widget_test():
    html = (ROOT / "now-playing-lyrics.html").read_text(encoding="utf-8")
    checks = Path(__file__).with_name("widget.js").read_text(encoding="utf-8")
    panel = (ROOT / "TearinBridge" / "panel.js").read_text(encoding="utf-8")
    panel_test = Path(__file__).with_name("tearin.js").read_text(encoding="utf-8")
    desktop = (ROOT / "src" / "tearin.js").read_text(encoding="utf-8")
    desktop = desktop.replace('location.origin !== "https://tearin-bot.ru" || ', "")
    desktop = desktop.replace("/*startup*/", '"restore"').replace("/*bridge*/", panel)
    panel_test = panel_test.replace("/*desktop-panel*/", desktop)
    return html.split("    applyVisualConfig();\n    loadServerConfig()")[0] + panel_test.replace(
        "/*panel*/", panel) + checks + "</script></body></html>"


class WidgetTest(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.folder = Path(temp.name)
        from preferences import Profile, defaults
        self.defaults = defaults
        self.profile = Profile(self.folder / "settings.ini")
        self.enterContext(patch.dict(BRIDGE["config"].__globals__, {"profile": self.profile}))

    def select(self, name):
        cfg = self.defaults()
        cfg["WIDGET"]["font"] = name
        self.profile.write(cfg)

    def test_font_import(self):
        client = APP.test_client()
        file = self.folder / "Шрифт 100%.ttf"
        file.write_bytes(b"bad")
        with self.assertRaises(ValueError):
            self.profile.add_font(file)
        font = Path(r"C:\Windows\Fonts\arial.ttf").read_bytes()
        file.write_bytes(font)
        for _ in range(2):
            self.assertEqual(self.profile.add_font(file), file.name)
        self.assertIn(file.name, self.profile.names())
        self.select(file.name)
        config = client.get("/config").json
        self.assertEqual(config["font"], file.name)
        with client.get(config["fontUrl"]) as response:
            self.assertEqual(response.mimetype, "font/ttf")
            self.assertEqual(response.data, font)
        for name in ("Inter", "../" + file.name, str(file)):
            self.select(name)
            self.assertIsNone(client.get("/config").json["fontUrl"])
            self.assertEqual(client.get("/font").status_code, 404)

    def test_in_chrome(self):
        chrome = Path(r"C:\Program Files\Google\Chrome\Application\chrome.exe")
        if not chrome.exists():
            self.skipTest("Chrome is not installed")
        self.select(self.profile.add_font(r"C:\Windows\Fonts\arial.ttf"))
        with make_server("127.0.0.1", 0, APP) as server:
            thread = threading.Thread(target=server.serve_forever)
            thread.start()
            try:
                result = subprocess.run([
                    str(chrome), "--headless", "--no-first-run", "--disable-background-networking",
                    "--disable-extensions", "--disable-sync", "--disable-gpu",
                    f"--user-data-dir={self.folder / 'chrome'}", "--virtual-time-budget=9000",
                    "--dump-dom", f"http://127.0.0.1:{server.server_port}/test",
                ], capture_output=True, timeout=30)
            finally:
                server.shutdown()
                thread.join()
        self.assertIn(b"<body>PASS</body>", result.stdout[-600:],
                      (result.stdout[-600:], result.stderr[-400:]))

    def test_font_settings(self):
        cfg = self.defaults()
        cfg["WIDGET"].update(text_scale="1.25", title_scale="2.4", font_scale="2.1", lyrics_scale="2.8")
        self.profile.write(cfg)
        import tkinter as tk
        from tkinter import ttk, filedialog
        root = tk.Tk()
        root.withdraw()
        self.addCleanup(root.destroy)

        def buttons(widget):
            for child in widget.winfo_children():
                if isinstance(child, ttk.Button):
                    yield child.cget("text"), child
                yield from buttons(child)

        def save_font():
            controls = dict(buttons(root))
            def pick_theme(parent):
                for child in parent.winfo_children():
                    if isinstance(child, ttk.Combobox) and "Кассета" in child.cget("values"):
                        child.set("Кассета")
                        return True
                    if pick_theme(child):
                        return True
            self.assertTrue(pick_theme(root))
            controls["+ Добавить"].invoke()
            controls["Сохранить"].invoke()

        self.enterContext(patch.object(tk, "Tk", return_value=root))
        self.enterContext(patch.object(root, "mainloop", save_font))
        self.enterContext(patch.object(filedialog, "askopenfilename",
                                       return_value=r"C:\Windows\Fonts\arial.ttf"))
        self.enterContext(patch("control_room.startup", return_value=""))
        ui = BRIDGE["ControlRoom"](root, self.profile, None,
                                   BRIDGE["requests"], lambda: [], "http://127.0.0.1:5000/widget", ROOT / "build")
        root.mainloop()
        saved = APP.test_client().get("/config").json
        self.assertEqual(saved["font"], "arial.ttf")
        self.assertEqual(saved["theme"], "cassette")
        self.assertNotIn("textScale", saved)
        self.assertEqual([saved[k] for k in ("titleScale", "fontScale", "lyricsScale")],
                         [3.0, 2.62, 3.0])


if __name__ == "__main__":
    unittest.main()
