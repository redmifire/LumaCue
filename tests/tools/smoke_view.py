from pathlib import Path
import tempfile,subprocess,threading,os,json,queue
from flask import Flask
from werkzeug.serving import make_server
app=Flask(__name__)
@app.route("/")
def mock():
    return """<div class="playing"><b>Alice</b><span>Track</span></div><script>
    localStorage.setItem("lumacue.fields",JSON.stringify({user:".playing b",title:".playing span"}));
    setInterval(()=>window.lumaCue?.('connect'),150);
    </script>"""
with tempfile.TemporaryDirectory() as folder,make_server("127.0.0.1",0,app) as server:
    threading.Thread(target=server.serve_forever,daemon=True).start()
    url="http://127.0.0.1:"+str(server.server_port)
    s=Path("desktop/Panel.cs").read_text("utf8").replace("https://tearin-bot.ru",url)
    s=s.replace("Shown += Start;", "Opacity=0; ShowInTaskbar=false; Shown += Start;")
    s=s.replace('Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData), "LumaCue", "WebView")','@"'+folder+'"')
    s=s.replace('MessageBox.Show(', 'output.WriteLine(')
    Path("build/MockView.cs").write_text(s,"utf8")
    code=Path("build_panel.py").read_text("utf8").replace("LumaCue.Panel.exe","TestView.exe").replace("desktop\\\\Panel.cs","build\\\\MockView.cs")
    exec(code)
    proc=subprocess.Popen(["build/edge/TestView.exe"],stdin=subprocess.PIPE,stdout=subprocess.PIPE,stderr=subprocess.PIPE,creationflags=subprocess.CREATE_NO_WINDOW)
    q=queue.Queue()
    threading.Thread(target=lambda:q.put(proc.stdout.readline()),daemon=True).start()
    try:
        result=q.get(timeout=12)
        print(result)
        assert json.loads(result)["user"]=="Alice"
    finally:
        try:
            print(proc.communicate(timeout=6))
        except subprocess.TimeoutExpired:
            proc.kill()
            raise
        server.shutdown()
