using System;
using System.IO;
using System.Threading;
using System.Windows.Forms;
using System.Drawing;

static class Tray {
    [STAThread]
    static void Main(string[] args) {
        Application.EnableVisualStyles();
        using (var menu = new ContextMenuStrip())
        using (var icon = new NotifyIcon()) {
            var output = new StreamWriter(Console.OpenStandardOutput()) { AutoFlush = true };
            Action<string> send = key => {
                try { output.WriteLine(key); }
                catch (IOException) { Application.Exit(); }
            };
            menu.Items.Add("LumaCue " + args[0]).Enabled = false;
            menu.Items.Add(new ToolStripSeparator());
            menu.Items.Add("Настройки", null, (s,e) => send("open"));
            menu.Items.Add("Копировать адрес OBS", null, (s,e) => send("copy"));
            menu.Items.Add("Просмотр виджета", null, (s,e) => send("preview"));
            menu.Items.Add("Панель Tearin Bot", null, (s,e) => send("bot"));
            menu.Items.Add("Информация", null, (s,e) => send("about"));
            menu.Items.Add(new ToolStripSeparator());
            menu.Items.Add("Выход", null, (s,e) => send("exit"));
            icon.Text = "LumaCue " + args[0];
            icon.Icon = Icon.ExtractAssociatedIcon(Application.ExecutablePath);
            icon.ContextMenuStrip = menu;
            icon.DoubleClick += (s,e) => send("open");
            icon.Visible = true;
            var thread = new Thread(() => {
                using (var input = new StreamReader(Console.OpenStandardInput()))
                    input.ReadToEnd();
                Application.Exit();
            });
            thread.IsBackground = true;
            thread.Start();
            Application.Run();
            icon.Visible = false;
        }
    }
}
