"""Stable Windows releases from the project repository."""
import hashlib
import json
import os
import re
import ssl
import subprocess
import sys
import certifi
import tempfile
from pathlib import Path
from urllib.request import Request, urlopen
from urllib.error import HTTPError, URLError

VERSION = "1.4.7"
REPO = "redmifire/LumaCue"
HOME = "https://github.com/" + REPO
LATEST = "https://api.github.com/repos/" + REPO + "/releases/latest"


def version(tag):
    if not re.fullmatch(r"v?[0-9]{1,6}\.[0-9]{1,6}\.[0-9]{1,6}", tag):
        raise ValueError("Неверный номер версии")
    return tuple(map(int, tag.lstrip("v").split(".")))


def open_release(resource, timeout):
    try:
        return urlopen(resource, timeout=timeout)
    except URLError as error:
        if not isinstance(error.reason, ssl.SSLCertVerificationError):
            raise

    # A stale Windows trust chain can choose an expired intermediate.
    # Retry with an independent trust store, keeping hostname and expiry checks.
    context = ssl.create_default_context(cafile=certifi.where())
    try:
        return urlopen(resource, timeout=timeout, context=context)
    except URLError as error:
        if not isinstance(error.reason, ssl.SSLCertVerificationError):
            raise
        raise ValueError("Не удалось проверить сертификат GitHub. Проверь дату и время Windows, "
                         "затем открой «История версий» для ручной загрузки.") from error


def notes(body):
    """Show plain text only. Keep all navigation on our own release page."""
    text = (body or "").replace("\r","").strip()[:16000]
    text = re.sub(r"\[([^\]\n]+)\]\([^)\n]+\)",r"\1",text)
    text = re.sub(r"(?m)^#{1,6} +","",text)
    text = re.sub(r"(?m)^[-*] +","• ",text)
    return text.replace("**","").replace("`","") or "Автор не добавил описание к этому выпуску."


def latest(current=VERSION):
    req = Request(LATEST, headers={"User-Agent": "LumaCue/" + current})
    try:
        with open_release(req, timeout=12) as response:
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
        return tag, asset["browser_download_url"], asset["size"], digest[7:], notes(release.get("body"))
    raise ValueError("В выпуске отсутствует LumaCue.exe.")


def download(release, folder):
    tag, url, size, expected = release[:4]
    digest = hashlib.sha256()
    path = None
    try:
        with tempfile.NamedTemporaryFile(dir=folder, prefix=".lumacue-", suffix=".tmp", delete=False) as out:
            path = Path(out.name)
            with open_release(url, timeout=30) as response:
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


def helper_folder():
    return Path(os.environ["LOCALAPPDATA"]) / "LumaCue" / "Updater"


def clean_helpers():
    # A running Windows executable is locked. Retry its removal at the next start.
    folder = helper_folder()
    for path in [folder / "Upgrade.exe", *folder.glob("Upgrade-????????.exe")]:
        try:
            path.unlink(missing_ok=True)
        except OSError:
            pass


def install(helper, target, staged, digest):
    # The one-file bootloader must be free to remove its extraction directory.
    # Run the helper from a separate directory and use a fresh extraction for the new EXE.
    folder = helper_folder()
    folder.mkdir(parents=True, exist_ok=True)
    copy = tempfile.NamedTemporaryFile(dir=folder, prefix="Upgrade-", suffix=".exe", delete=False)
    executable = Path(copy.name)
    try:
        with copy:
            copy.write(helper.read_bytes())
        env = {key:value for key,value in os.environ.items()
               if not key.upper().startswith("_PYI_") and key.upper() != "_MEIPASS2"}
        env["PYINSTALLER_RESET_ENVIRONMENT"] = "1"
        # Windows one-file builds have an outer process which owns the DLL directory.
        bootloader = os.getppid() if getattr(sys, "frozen", False) else 0
        return subprocess.Popen([str(executable), str(os.getpid()), str(target), str(staged), digest, str(bootloader)],
                                cwd=target.parent, env=env, creationflags=subprocess.CREATE_NO_WINDOW)
    except Exception:
        executable.unlink(missing_ok=True)
        raise
