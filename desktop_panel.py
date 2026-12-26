"""Own the lifetime of the two WebView2 windows and their private pipes."""
import json
import subprocess
import sys
import threading
from pathlib import Path


class DesktopPanels:
    def __init__(self, requests, load_settings, widget_url):
        self.requests = requests
        self.load_settings = load_settings
        self.widget_url = widget_url
        self.windows = {}
        self.lock = threading.Lock()

    def open(self, preview=False):
        with self.lock:
            process = self.windows.get(preview)
            if process and process.poll() is None:
                process.stdin.write(b"show\n")
                process.stdin.flush()
                return
            base = Path(getattr(sys, "_MEIPASS", Path(__file__).parent / "build"))
            args = [str(base / "edge" / "LumaCue.Panel.exe")]
            if preview:
                args.append(self.widget_url)
            process = subprocess.Popen(args, stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                                       stderr=subprocess.DEVNULL, creationflags=subprocess.CREATE_NO_WINDOW)
            self.windows[preview] = process
            threading.Thread(target=self._read, args=(process, preview), daemon=True).start()

    def _read(self, process, preview):
        tracking = False
        try:
            for line in process.stdout:
                if preview or self.requests.stop.is_set():
                    continue
                try:
                    data = json.loads(line)
                    with self.requests.lock:
                        cfg = self.load_settings()["REQUESTS"]
                        if cfg["mode"] != "Tearin Bot" or not cfg.getboolean("enabled"):
                            tracking = False
                            continue
                        if data.get("disconnect") is True:
                            if tracking:
                                self.requests.clear()
                            tracking = False
                        else:
                            tracking = True
                            self.requests.tearin(data, cfg)
                except Exception as exc:
                    self.requests.status = "Ошибка панели · " + type(exc).__name__
        finally:
            process.wait()
            process.stdout.close()
            process.stdin.close()
            with self.lock:
                if self.windows.get(preview) is process:
                    del self.windows[preview]
                    if tracking:
                        with self.requests.lock:
                            if self.load_settings()["REQUESTS"]["mode"] == "Tearin Bot":
                                self.requests.clear()

    def close(self):
        with self.lock:
            windows = list(self.windows.values())
        for process in windows:
            process.stdin.close()
            try:
                process.wait(timeout=3)
            except subprocess.TimeoutExpired:
                process.terminate()
