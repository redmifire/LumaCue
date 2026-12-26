"""Stable Windows releases from the project repository."""
import hashlib
import json
import os
import re
import subprocess
import tempfile
from pathlib import Path
from urllib.request import Request, urlopen
from urllib.error import HTTPError

VERSION = "1.4.0"
REPO = "redmifire/LumaCue"
HOME = "https://github.com/" + REPO
LATEST = "https://api.github.com/repos/" + REPO + "/releases/latest"


def version(tag):
    if not re.fullmatch(r"v?[0-9]{1,6}\.[0-9]{1,6}\.[0-9]{1,6}", tag):
        raise ValueError("Неверный номер версии")
    return tuple(map(int, tag.lstrip("v").split(".")))


def latest(current=VERSION):
    req = Request(LATEST, headers={"User-Agent": "LumaCue/" + current})
    try:
        with urlopen(req, timeout=12) as response:
            release = json.loads(response.read(2_000_000))
    except HTTPError as exc:
        if exc.code == 404:
            raise ValueError("На GitHub пока нет доступных выпусков.") from exc
        raise
    tag = release["tag_name"]
    if release["draft"] or release["prerelease"] or version(tag) <= version(current):
        return None
    for asset in release["assets"]:
        if asset["name"] != "LumaCue.exe":
            continue
        digest = asset.get("digest") or ""
        if (asset["browser_download_url"] != f"{HOME}/releases/download/{tag}/LumaCue.exe"
                or not re.fullmatch(r"sha256:[a-f0-9]{64}", digest)
                or not 0 < asset["size"] <= 209715200):
            raise ValueError("Не удалось проверить данные выпуска.")
        return tag, asset["browser_download_url"], asset["size"], digest[7:]
    raise ValueError("В выпуске отсутствует LumaCue.exe.")


def download(release, folder):
    tag, url, size, expected = release
    digest = hashlib.sha256()
    path = None
    try:
        with tempfile.NamedTemporaryFile(dir=folder, prefix=".lumacue-", suffix=".tmp", delete=False) as out:
            path = Path(out.name)
            with urlopen(url, timeout=30) as response:
                if not response.geturl().startswith("https://"):
                    raise ValueError("Небезопасный адрес загрузки")
                while chunk := response.read(256 * 1024):
                    if out.tell() + len(chunk) > size:
                        raise ValueError("Неверный размер обновления")
                    digest.update(chunk)
                    out.write(chunk)
            if out.tell() != size or digest.hexdigest() != expected:
                raise ValueError("Проверка SHA-256 не пройдена. Повтори загрузку.")
        return path
    except Exception:
        if path:
            path.unlink(missing_ok=True)
        raise


def install(helper, target, staged, digest):
    subprocess.Popen([str(helper), str(os.getpid()), str(target), str(staged), digest],
                     cwd=target.parent, creationflags=subprocess.CREATE_NO_WINDOW)

