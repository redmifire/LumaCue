"""Composition root for LumaCue on Windows."""
import base64
import ctypes
import platform
import logging
from pathlib import Path
import sys
import threading
import traceback
import tkinter as tk
from tkinter import messagebox
from flask import Flask, request, send_file, abort, jsonify
from flask_cors import CORS
from werkzeug.serving import make_server
import subprocess
from winrt.windows.media.control import GlobalSystemMediaTransportControlsSessionManager

from desktop_panel import DesktopPanels
from song_requests import SongRequests
from preferences import Profile, prepare_data
from media_catalog import MediaCatalog
from control_room import ControlRoom
from updater import VERSION, clean_helpers

BASE = Path(sys.executable if getattr(sys, "frozen", False) else __file__).resolve().parent
RESOURCES = Path(getattr(sys, "_MEIPASS", BASE))
profile = Profile(BASE / "LumaCue.data" / "settings.ini")
media = MediaCatalog()
requests = SongRequests(GlobalSystemMediaTransportControlsSessionManager)
app = Flask("lumacue", static_folder=None)
CORS(app, resources={r"/(config|font|covers/.*|now-playing|sessions)": {"origins":"*"}})
requests.register(app, profile.read)


@app.get("/")
@app.get("/widget")
def widget():
    return send_file(RESOURCES / "now-playing-lyrics.html", max_age=0)


@app.get("/config")
def config():
    return jsonify(profile.visual())


@app.get("/font")
def font():
    file = profile.font(profile.read()["WIDGET"]["font"])
    if not file:
        abort(404)
    return send_file(file, mimetype="font/" + file.suffix.lower()[1:])


@app.get("/covers/<key>")
def cover(key):
    pixels = media.pictures.get("/covers/" + key)
    if not pixels:
        abort(404)
    mime = "image/png" if pixels.startswith(b"\x89PNG") else "image/jpeg"
    return app.response_class(pixels, mimetype=mime, headers={"Cache-Control":"private, max-age=86400"})


def expand(session):
    info = session["media_properties"]
    image = media.pictures.get(info.get("Thumbnail"))
    if not image:
        return session
    encoded = base64.b64encode(image).decode("ascii")
    return dict(session, media_properties=dict(info, Thumbnail="data:image/jpeg;base64," + encoded))


@app.get("/now-playing")
def playing():
    result = requests.overlay(dict(media.read(), app_version=VERSION, os=platform.platform()))
    if request.args.get("covers") != "url":
        result["sessions"] = [expand(s) for s in result["sessions"]]
        if result.get("song_request"):
            result["song_request"] = expand(result["song_request"])
    return jsonify(result)


def sources():
    return sorted({s["source_app_id"] for s in media.read()["sessions"]})


@app.get("/sessions")
def sessions():
    return jsonify(sources())


def main():
    logging.getLogger("werkzeug").setLevel(logging.ERROR)
    kernel = ctypes.WinDLL("kernel32", use_last_error=True)
    kernel.CreateMutexW.restype = ctypes.c_void_p
    instance = kernel.CreateMutexW(None, False, r"Local\LumaCue.Desktop")
    if instance and ctypes.get_last_error() == 183:
        ctypes.windll.user32.MessageBoxW(0, "Откройте настройки через значок в трее.", "LumaCue уже запущена", 64)
        return
    root = tk.Tk()
    root.withdraw()
    try:
        prepare_data(BASE, Path(sys.executable) if getattr(sys, "frozen", False) else None)
        server = profile.read()["SERVER"]
        port = server.getint("port")
        address = f"http://127.0.0.1:{port}/widget"
        httpd = make_server(server["host"], port, app, threaded=True)
    except (Exception, SystemExit) as exc:
        messagebox.showerror("LumaCue", f"Проверьте settings.ini и доступность порта. Возможно, LumaCue уже запущена.\n{exc}")
        root.destroy()
        return
    panels = DesktopPanels(requests, profile.read, address)
    threading.Thread(target=httpd.serve_forever, daemon=True).start()
    threading.Thread(target=requests.monitor, args=(profile.read,), daemon=True).start()
    ui = ControlRoom(root, profile, panels, requests, sources, address, RESOURCES)
    events = {"open":ui.show, "copy":ui.copy_url, "preview":lambda:panels.open(True),
              "bot":ui.tearin, "about":ui.about, "exit":root.quit}
    base = RESOURCES if getattr(sys, "frozen", False) else BASE / "build"
    tray = subprocess.Popen([str(base / "edge" / "Tray.exe"), VERSION], stdin=subprocess.PIPE,
                            stdout=subprocess.PIPE, creationflags=subprocess.CREATE_NO_WINDOW)

    def listen():
        for line in tray.stdout:
            callback = events.get(line.decode("ascii").strip())
            if callback:
                root.after(0, callback)
        root.after(0, ui.show)

    threading.Thread(target=listen, daemon=True).start()
    if "--tray" not in sys.argv:
        ui.show()
    try:
        root.after(6000, clean_helpers)
        root.mainloop()
    finally:
        requests.stop.set()
        panels.close()
        requests.clear()
        tray.stdin.close()
        try:
            tray.wait(3)
        except subprocess.TimeoutExpired:
            tray.terminate()
        httpd.shutdown()
        root.destroy()


if __name__ == "__main__":
    try:
        main()
    except Exception:
        log = profile.path.parent / "lumacue-error.log"
        try:
            log.write_text(traceback.format_exc(), encoding="utf-8")
            detail = str(log)
        except OSError:
            detail = traceback.format_exc()
        ctypes.windll.user32.MessageBoxW(0, "Ошибка запуска.\n" + detail, "LumaCue", 16)
