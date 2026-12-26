import importlib.metadata as meta
from pathlib import Path
import sys
import hashlib
names = [n.strip().split("==")[0] for n in Path("requirements.txt").read_text().splitlines() if n.strip()]
names.extend(["blinker","click","itsdangerous","jinja2","markupsafe","werkzeug","typing-extensions","pyinstaller","packaging","altgraph","pefile","pywin32-ctypes","pyinstaller-hooks-contrib"])
parts = []
for name in sorted(set(names)):
    pkg = meta.distribution(name)
    parts.append(f"{pkg.name} {pkg.version}\nhttps://pypi.org/project/{pkg.name}/{pkg.version}/")
    for item in pkg.files:
        if item.name.upper().startswith(("LICENSE", "NOTICE", "COPYING")):
            parts.append(item.locate().read_text("utf8",errors="replace"))
    if name == "flask-cors":
        parts.append(Path("docs/Flask-Cors-LICENSE.txt").read_text("utf8"))
for file in [Path(sys.base_prefix)/"LICENSE.txt",Path("build/edge/LICENSE.txt"),Path("build/edge/NOTICE.txt")]:
    parts.append(file.read_text("utf8",errors="replace"))
for folder in ("tcl8.6","tk8.6"):
    path = Path(sys.base_prefix)/"tcl"/folder/"license.terms"
    if path.exists():
        parts.append(path.read_text(encoding="utf-8",errors="replace"))
Path("build/edge/THIRD_PARTY.txt").write_text("\n\n".join(parts),encoding="utf8")

