using System;
using System.IO;
using System.Drawing;
using System.Text;
using System.Threading;
using System.Windows.Forms;
using Microsoft.Web.WebView2.Core;
using Microsoft.Web.WebView2.WinForms;

class PanelWindow : Form {
    readonly WebView2 browser = new WebView2 { Dock = DockStyle.Fill };
    readonly FlowLayoutPanel bar = new FlowLayoutPanel { Dock = DockStyle.Top, Height = 50, Padding = new Padding(6) };
    readonly Label state = new Label { AutoSize = true, Padding = new Padding(8,8,0,0) };
    readonly Label site = new Label { Dock = DockStyle.Bottom, Height = 26, Padding = new Padding(10,4,0,0) };
    readonly System.Windows.Forms.Timer timer = new System.Windows.Forms.Timer { Interval = 750 };
    readonly StreamWriter output = new StreamWriter(Console.OpenStandardOutput(), new UTF8Encoding(false)) { AutoFlush = true };
    NotifyIcon tray;
    readonly string preview;
    bool installed, busy, active;
    bool firstPage = true;
    bool background;
    string lastSnapshot;
    readonly System.Diagnostics.Stopwatch heartbeat = new System.Diagnostics.Stopwatch();

    [STAThread]
    static void Main(string[] args) {
        Application.EnableVisualStyles();
        Application.Run(new PanelWindow(args.Length == 1 ? args[0] : null));
    }
    void Add(string caption, Action action) {
        var b = new Button { Text = caption, AutoSize = true, Height = 32, FlatStyle = FlatStyle.Flat,
            BackColor = Color.FromArgb(43,42,45), ForeColor = ForeColor };
        b.FlatAppearance.BorderSize = 0;
        b.Click += delegate { action(); };
        bar.Controls.Add(b);
    }
    PanelWindow(string url) {
        preview = url;
        Icon = Icon.ExtractAssociatedIcon(Application.ExecutablePath);
        Text = "LumaCue   /   " + (url == null ? "Tearin Bot" : "OBS");
        Width = url == null ? 1160 : 560;
        Height = url == null ? 800 : 600;
        MinimumSize = new Size(url == null ? 880 : 280, 320);
        StartPosition = FormStartPosition.CenterScreen;
        Font = new Font("Segoe UI", 10);
        BackColor = Color.FromArgb(20,20,23);
        browser.DefaultBackgroundColor = BackColor;
        ForeColor = Color.FromArgb(251,218,197);
        Controls.Add(browser);
        if (url == null) {
            tray = new NotifyIcon { Icon = Icon, Text = "LumaCue — Tearin Bot", Visible = true };
            tray.DoubleClick += (sender, e) => ShowPanel();
            var menu = new ContextMenuStrip();
            menu.Items.Add("Открыть Tearin Bot", null, (sender, e) => ShowPanel());
            tray.ContextMenuStrip = menu;
            FormClosed += (sender, e) => { tray.Visible = false; tray.Dispose(); };
            Controls.Add(bar);
            Controls.Add(site);
            Add("Назад", () => { if (browser.CanGoBack) browser.GoBack(); });
            Add("Обновить", () => { if (browser.CoreWebView2 != null) browser.Reload(); });
            Add("Выбрать поля", () => Command("wizard"));
            Add("Запомнить очередь", () => Command("remember"));
            Add("Подключить", () => Command("connect"));
            Add("Отключить", () => Command("disconnect"));
            bar.Controls.Add(state);
            state.Text = "Откройте очередь в Tearin Bot";
        } else {
            site.Text = "Предпросмотр OBS  ·  включите музыку для показа виджета";
            Controls.Add(site);
        }
        Shown += Start;
        VisibleChanged += UpdateBackground;
        Resize += UpdateBackground;
        timer.Tick += Poll;
        FormClosing += (sender, e) => {
            if (preview == null && e.CloseReason == CloseReason.UserClosing) {
                e.Cancel = true;
                Hide();
            }
        };
    }
    protected override void SetVisibleCore(bool visible) {
        // Once the parent is hidden WinForms can skip the child's VisibleChanged.
        // Notify WebView2 first so the renderer stops producing frames.
        if (!visible && browser != null && !browser.IsDisposed) browser.Visible = false;
        base.SetVisibleCore(visible);
    }
    void UpdateBackground(object sender, EventArgs e) {
        bool hidden = !Visible || WindowState == FormWindowState.Minimized;
        if (background == hidden) return;
        background = hidden;
        // Hide the WebView controller too. Keep the document and its player alive.
        browser.Visible = !hidden;
        if (installed) Command(hidden ? "background" : "foreground");
    }
    void ShowPanel() {
        Show();
        if (WindowState == FormWindowState.Minimized) WindowState = FormWindowState.Normal;
        Activate();
    }
    bool Trusted() {
        var uri = browser.Source;
        return uri != null && uri.GetLeftPart(UriPartial.Authority) == "https://tearin-bot.ru";
    }
    void Disconnect() {
        timer.Stop();
        lastSnapshot = null;
        if (active) output.WriteLine("{\"disconnect\":true}");
        active = false;
    }
    async void Start(object sender, EventArgs e) {
        var reader = new Thread(() => {
            var input = new StreamReader(Console.OpenStandardInput());
            string line;
            while ((line = input.ReadLine()) != null) {
                if (line == "show" && IsHandleCreated) BeginInvoke((Action)(() => {
                    ShowPanel();
                }));
            }
            Application.Exit();
        });
        reader.IsBackground = true;
        reader.Start();
        try {
            var folder = Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData), "LumaCue", "WebView");
            var env = await CoreWebView2Environment.CreateAsync(null, folder);
            await browser.EnsureCoreWebView2Async(env);
            var core = browser.CoreWebView2;
            core.Settings.AreHostObjectsAllowed = false;
            core.Settings.IsWebMessageEnabled = false;
            core.Settings.IsPasswordAutosaveEnabled = false;
            core.NewWindowRequested += (s,a) => {
                a.Handled = true;
                if (a.Uri.StartsWith("https://")) core.Navigate(a.Uri);
            };
            core.NavigationStarting += (s,a) => {
                installed = false;
                Disconnect();
                state.Text = "Загрузка…";
            };
            if (preview == null)
                core.SourceChanged += (s,a) => site.Text = browser.Source.GetLeftPart(UriPartial.Authority);
            core.NavigationCompleted += Loaded;
            core.Navigate(preview ?? "https://tearin-bot.ru/");
        } catch (Exception err) {
            MessageBox.Show("Проверьте установку Microsoft Edge WebView2.\n" + err.Message, "LumaCue");
            Close();
        }
    }
    async void Loaded(object sender, CoreWebView2NavigationCompletedEventArgs args) {
        if (preview != null) return;
        if (!Trusted()) { state.Text = "Войдите в аккаунт"; return; }
        try {
            using (var file = new StreamReader(typeof(PanelWindow).Assembly.GetManifestResourceStream("panel.js"))) {
                string result = await browser.ExecuteScriptAsync("(() => { if(location.origin !== 'https://tearin-bot.ru') return false; const lumaDesktop=true;\n" + file.ReadToEnd() + "\nreturn true; })()");
                installed = result == "true";
            }
            string restore = firstPage ? "startup" : "restore";
            firstPage = false;
            if (installed && await browser.ExecuteScriptAsync("window.lumaCue('" + restore + "')") == "true" && installed && Trusted()) {
                state.Text = "Поля загружены · подключение…";
                timer.Start();
                Poll(null, EventArgs.Empty);
            } else {
                state.Text = installed ? "Подключите сохранённые поля или выберите новые" : "Обновите страницу";
            }
            if (installed && background) Command("background");
        } catch { state.Text = "Обновите страницу"; }
    }
    async void Command(string name) {
        if (!installed || !Trusted()) { state.Text = "Откройте очередь Tearin Bot"; return; }
        try {
            string result = await browser.ExecuteScriptAsync("window.lumaCue('" + name + "')");
            if (name == "remember") {
                state.Text = result == "true" ? "Очередь сохранена" : "Откройте страницу очереди";
                return;
            }
            if (name == "disconnect") { Disconnect(); state.Text = "Отключено"; }
            else if (result == "false") state.Text = "Сначала выберите поля";
            else if (name == "connect" || name == "wizard") {
                timer.Start();
                Poll(null, EventArgs.Empty);
            }
        } catch { state.Text = "Обновите страницу"; }
    }
    async void Poll(object sender, EventArgs e) {
        if (!installed || busy || !Trusted()) return;
        busy = true;
        try {
            string data = await browser.ExecuteScriptAsync("window.lumaCue('read')");
            if (installed && timer.Enabled && Trusted() && data.StartsWith("{") && data.Length < 4096) {
                if (data == lastSnapshot && heartbeat.ElapsedMilliseconds < 5000) return;
                lastSnapshot = data;
                heartbeat.Restart();
                active = true;
                output.WriteLine(data);
                const string connected = "Подключено  ·  окно можно закрыть";
                if (state.Text != connected) state.Text = connected;
            }
        } catch { state.Text = "Нет связи с панелью"; }
        finally { busy = false; }
    }
}
