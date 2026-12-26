from pathlib import Path
import sys,tempfile,subprocess,threading,os,json,queue
from flask import Flask
from werkzeug.serving import make_server
app=Flask(__name__)
@app.route("/")
def mock():
    return """<script>
    localStorage.setItem("lumacue.fields",JSON.stringify({user:".playing b",title:".playing span"}));
    localStorage.setItem("lumacue.queue.v1",JSON.stringify({route:"/queue?queue=2",choice:{path:"select",value:"2",label:"Music"}}));
    </script>"""

@app.route("/queue")
def restored_queue():
    return """<select><option value="1">Other</option><option value="2">Music</option></select><div class="playing"><b>Alice</b><span>Track</span></div><script>
    function report() { document.querySelector("span").textContent = document.visibilityState+"-"+document.querySelector("select").value; }
    document.querySelector("select").addEventListener("change",report);
    document.addEventListener("visibilitychange",report);
    report();
    </script>"""
with tempfile.TemporaryDirectory() as folder,make_server("127.0.0.1",0,app) as server:
    threading.Thread(target=server.serve_forever,daemon=True).start()
    url="http://127.0.0.1:"+str(server.server_port)
    s=Path("desktop/Panel.cs").read_text("utf8").replace("https://tearin-bot.ru",url)
    s=s.replace("Shown += Start;", "Opacity=0; ShowInTaskbar=false; Shown += Start;")
    s=s.replace('installed = result == "true";', 'installed = result == "true"; Close();')
    s=s.replace('Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData), "LumaCue", "WebView")','@"'+folder+'"')
    s=s.replace('MessageBox.Show(', 'output.WriteLine(')
    Path("build/MockView.cs").write_text(s,"utf8")
    code=Path("build_panel.py").read_text("utf8").replace("LumaCue.Panel.exe","TestView.exe").replace("desktop\\\\Panel.cs","build\\\\MockView.cs")
    sys.path.insert(0,str(Path.cwd()))
    exec(code)
    proc=subprocess.Popen(["build/edge/TestView.exe"],stdin=subprocess.PIPE,stdout=subprocess.PIPE,stderr=subprocess.PIPE,creationflags=subprocess.CREATE_NO_WINDOW)
    q=queue.Queue()
    def read_panel():
        for line in proc.stdout:
            q.put(json.loads(line))
    threading.Thread(target=read_panel,daemon=True).start()
    try:
        result=q.get(timeout=12)
        assert result["user"]=="Alice" and result["title"]=="hidden-2", result
        proc.stdin.write(b"show\n")
        proc.stdin.flush()
        restored=q.get(timeout=6)
        assert restored["title"]=="visible-2", restored
        print("WebView2 hidden in tray, queue active and window restored")
    finally:
        try:
            print(proc.communicate(timeout=6))
        except subprocess.TimeoutExpired:
            proc.kill()
            raise
        server.shutdown()

