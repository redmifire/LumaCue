"""Build the bundled LumaCue WebView2 window with the Windows framework compiler."""
import hashlib
import os
from pathlib import Path
import subprocess
import urllib.request
import zipfile
from lumacue_brand import app_icon

out = Path("build/edge")
out.mkdir(parents=True, exist_ok=True)
app_icon().save(out / "LumaCue.ico")
version = "1.0.4402.50"
package = out / "webview.zip"
if not package.exists():
    urllib.request.urlretrieve(
        f"https://api.nuget.org/v3-flatcontainer/microsoft.web.webview2/{version}/microsoft.web.webview2.{version}.nupkg",
        package)
if hashlib.sha256(package.read_bytes()).hexdigest() != "ce932a5fc2e49a050839434eec3d31f8ff0b7cb8e2ffcc79cb541b256f4b1f2b":
    raise ValueError("Unexpected WebView2 package")
refs = ["Microsoft.Web.WebView2.Core.dll", "Microsoft.Web.WebView2.WinForms.dll"]
with zipfile.ZipFile(package) as archive:
    for resource in [*("lib/net462/" + ref for ref in refs), "runtimes/win-x64/native/WebView2Loader.dll",
                     "LICENSE.txt", "NOTICE.txt"]:
        (out / Path(resource).name).write_bytes(archive.read(resource))
compiler = Path(os.environ["WINDIR"]) / "Microsoft.NET/Framework64/v4.0.30319/csc.exe"
subprocess.run([compiler, "/nologo", "/target:winexe", "/platform:x64", "/codepage:65001",
                "/out:" + str(out / "LumaCue.Panel.exe"), "/resource:TearinBridge\\panel.js,panel.js",
                "/win32icon:" + str(out / "LumaCue.ico"),
                *("/reference:" + str(out / ref) for ref in refs), "desktop\\Panel.cs"], check=True)
subprocess.run([compiler, "/nologo", "/target:winexe", "/platform:x64", "/codepage:65001",
                "/out:" + str(out / "Upgrade.exe"), "desktop\\Upgrade.cs"], check=True)
subprocess.run([compiler, "/nologo", "/target:winexe", "/platform:x64", "/codepage:65001",
                "/out:" + str(out / "Tray.exe"), "/win32icon:" + str(out / "LumaCue.ico"),
                "desktop\\Tray.cs"], check=True)
