"""Persist the OBS profile with a single writer and a private requests section."""
import configparser
import os
from pathlib import Path
import tempfile
import threading
import time
import re
import ctypes
from PIL import ImageFont

THEMES = {"album-art":"Обложка", "cassette":"Кассета", "matte-dark":"Матовая",
          "minimal":"Минимализм", "crew-dark":"Панель · тёмная", "crew-light":"Панель · светлая"}
WIDGET = dict(theme="album-art", font="Inter", title_scale=1., font_scale=1., lyrics_scale=1.,
              show_title=True, show_artist=True, show_lyrics=True, show_art=True, show_progress=True,
              text_align="left", swap_artist_title=False, auto_accent=True, use_custom_colors=True,
              text_color="#fff8f2", artist_color="#d6b29c", accent="#dfc1ae", opacity=.92, offset=0,
              dim=.42, source="", exclude_sources="", show_while_paused=False, auto_hide=False,
              display_duration=5., poll_interval=750, max_width=0, vertical_alignment="align-to-center",
              corner_radius=16, shadow=True, shadow_opacity=.62, shadow_blur=26, tilt=True,
              rotate_x=3., rotate_y=14., rotate_z=-1.6, sway=True, sway_intensity=1., sway_speed=1.,
              show_animation="slide-in-from-bottom", hide_animation="slide-out-bottom", anim_duration=460)
SECTIONS = {
    "SERVER": dict(port=5000, host="127.0.0.1"),
    "REQUESTS": dict(mode="Tearin Bot", player="", request_player="", enabled=False,
                     pause_on_enqueue=True, token="", nightbot_token=""),
    "WIDGET": WIDGET,
}
FORMATS = {".ttf", ".woff", ".woff2", ".otf"}


def defaults():
    cfg = configparser.ConfigParser(interpolation=None)
    cfg.read_dict(SECTIONS)
    return cfg


def prepare_data(folder, executable=None):
    """Keep portable data together. Run only after acquiring the desktop mutex."""
    data = folder / "LumaCue.data"
    data.mkdir(exist_ok=True)
    if os.name == "nt":
        kernel = ctypes.windll.kernel32
        attributes = kernel.GetFileAttributesW(str(data))
        if attributes != -1 and not attributes & 2:
            kernel.SetFileAttributesW(str(data), attributes | 2)

    old = folder / "settings.ini"
    settings = data / old.name
    if old.is_file() and not settings.exists():
        legacy = configparser.ConfigParser(interpolation=None)
        legacy.read(old, encoding="utf-8-sig")
        if legacy.has_section("WIDGET") or legacy.has_section("SERVER"):
            old.rename(settings)
    fonts = folder / "fonts"
    if settings.exists() and not old.exists() and fonts.is_dir() and not (data / "fonts").exists():
        fonts.rename(data / "fonts")
    for name in ("lumacue-error.log", executable.name + ".bak" if executable else None):
        if name and (folder / name).is_file() and not (data / name).exists():
            try:
                (folder / name).rename(data / name)
            except OSError:
                pass

    # Only expired download files created with our NamedTemporaryFile pattern.
    cutoff = time.time() - 86400
    for path in folder.glob(".lumacue-????????.tmp"):
        if re.fullmatch(r"\.lumacue-[a-z0-9_]{8}\.tmp", path.name):
            try:
                if path.is_file() and not path.is_symlink() and path.stat().st_mtime < cutoff:
                    path.unlink()
            except OSError:
                pass


class Profile:
    def __init__(self, path):
        self.path = Path(path)
        self.fonts = self.path.parent / "fonts"
        self.lock = threading.RLock()
        self.current = None
        self.modified = None

    def read(self):
        with self.lock:
            if not self.path.exists():
                self.write(defaults())
            stamp = self.path.stat().st_mtime_ns
            if stamp != self.modified:
                config = configparser.ConfigParser(interpolation=None)
                config.read(self.path, encoding="utf-8-sig")
                for group, options in SECTIONS.items():
                    if not config.has_section(group):
                        config.add_section(group)
                    row = config[group]
                    if group == "WIDGET":
                        if "title_scale" not in row:
                            row["title_scale"] = row.get("font_scale","1")
                            if row.getfloat("lyrics_scale",1) == 1:
                                row["lyrics_scale"] = row["title_scale"]
                            row["auto_accent"] = "true"
                        factor = float(row.pop("text_scale", "1"))
                        for key in ("title_scale", "font_scale", "lyrics_scale"):
                            row[key] = str(min(3.,max(.5,round(row.getfloat(key,1)*factor,2))))
                    for name, value in options.items():
                        row.setdefault(name, str(value))
                self.current, self.modified = config, stamp
            return self.current

    def write(self, config):
        with self.lock:
            with tempfile.NamedTemporaryFile(mode="w", encoding="utf8", dir=self.path.parent, delete=False) as out:
                config.write(out)
            try:
                os.replace(out.name, self.path)
                self.modified = None
            finally:
                Path(out.name).unlink(missing_ok=True)

    def font(self, name):
        if not name or Path(name).name != name or Path(name).suffix.lower() not in FORMATS:
            return None
        candidate = self.fonts / name
        if candidate.is_file() and candidate.resolve().parent == self.fonts.resolve():
            return candidate

    def add_font(self, source):
        file = Path(source)
        if file.suffix.lower() not in FORMATS or not 0 < file.stat().st_size <= 32*1024*1024:
            raise ValueError("Выберите TTF, OTF, WOFF или WOFF2 до 32 МБ")
        content = file.read_bytes()
        if file.suffix.lower().startswith(".woff"):
            if content[:4] != {".woff":b"wOFF",".woff2":b"wOF2"}[file.suffix.lower()] or len(content)<44:
                raise ValueError("Повреждённый веб-шрифт")
        else:
            try:
                ImageFont.truetype(str(file), 16)
            except OSError as error:
                raise ValueError("Повреждённый файл шрифта") from error
        self.fonts.mkdir(exist_ok=True)
        number = 1
        target = self.fonts / file.name
        while target.exists():
            if content == target.read_bytes():
                return target.name
            number += 1
            target = self.fonts / f"{file.stem} ({number}){file.suffix}"
        target.write_bytes(content)
        return target.name

    def names(self):
        names = ["Inter", "Segoe UI", "Arial", "Archivo", "Montserrat", "Roboto", "SF Pro Display", "IBM Plex Mono", "Consolas"]
        return names + sorted(f.name for f in self.fonts.glob("*") if self.font(f.name))

    def visual(self):
        widget = self.read()["WIDGET"]
        result = {}
        for key, default in WIDGET.items():
            first, *rest = key.split("_")
            label = first + "".join(word.capitalize() for word in rest)
            try:
                result[label] = widget.getboolean(key) if isinstance(default,bool) else type(default)(widget[key].strip())
            except ValueError:
                result[label] = default
        path = self.font(result["font"])
        result["fontUrl"] = f"/font?v={path.stat().st_mtime_ns}" if path else None
        return result
