from PyInstaller.archive.readers import CArchiveReader
import pathlib,tempfile,shutil,subprocess,socket,urllib.request,json,time,psutil
p=pathlib.Path("dist/LumaCue.exe")
arc=CArchiveReader(str(p))
print([k for k in arc.toc if k.startswith("edge")])
assert "settings.ini" not in arc.toc
assert arc.extract("now-playing-lyrics.html")==pathlib.Path("now-playing-lyrics.html").read_bytes()
for name in ["LumaCue.Panel.exe","WebView2Loader.dll","Microsoft.Web.WebView2.Core.dll","Microsoft.Web.WebView2.WinForms.dll"]:
    assert arc.extract("edge\\"+name)==(pathlib.Path("build/edge")/name).read_bytes()
assert "desktop_panel" in arc.open_embedded_archive("PYZ.pyz").toc
with tempfile.TemporaryDirectory() as td:
    dest=pathlib.Path(td)
    exe=dest/p.name
    shutil.copyfile(p,exe)
    with socket.socket() as sock:
        sock.bind(("127.0.0.1",0))
        port=sock.getsockname()[1]
    (dest/"settings.ini").write_text("[SERVER]\nhost=127.0.0.1\nport="+str(port)+"\n")
    process=subprocess.Popen([exe,"--tray"],cwd=td,creationflags=subprocess.CREATE_NO_WINDOW)
    try:
        for i in range(60):
            if process.poll() is not None: raise RuntimeError("Exited before startup")
            try:
                base="http://127.0.0.1:"+str(port)
                cfg=json.load(urllib.request.urlopen(base+"/config",timeout=.4))
                assert cfg["autoAccent"] and cfg["titleScale"]==1 and "token" not in cfg
                assert urllib.request.urlopen(base+"/widget").read()==arc.extract("now-playing-lyrics.html")
                print("Frozen app and OBS page OK")
                break
            except OSError:
                time.sleep(.2)
        else: raise TimeoutError()
    finally:
        if process.poll() is None:
            for child in psutil.Process(process.pid).children():
                child.terminate()
            process.wait(timeout=10)
