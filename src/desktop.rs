use crate::*;
use tao::{
    dpi::{LogicalSize, PhysicalPosition},
    event::{Event, WindowEvent},
    event_loop::{ControlFlow, EventLoopBuilder, EventLoopProxy, EventLoopWindowTarget},
    platform::windows::{IconExtWindows, WindowExtWindows},
    window::{Icon, Window, WindowBuilder},
};
use tray_icon::{
    TrayIconBuilder, TrayIconEvent,
    menu::{Menu, MenuEvent, MenuItem},
};
use windows::{Win32::System::Registry::*, core::w};
use wry::{
    NewWindowResponse, PageLoadEvent, WebContext, WebView, WebViewBuilder, WebViewBuilderExtWindows,
};

#[cfg(target_env = "gnu")]
fn load_webview() -> Result<()> {
    use std::sync::OnceLock;
    use windows::core::HSTRING;
    static LOADED: OnceLock<()> = OnceLock::new();
    if LOADED.get().is_some() {
        return Ok(());
    }
    let bytes = include_bytes!(env!("LUMACUE_LOADER"));
    let file = data().join("WebView2Loader.dll");
    if fs::read(&file).ok().as_deref() != Some(bytes) {
        let tmp = data().join("WebView2Loader.tmp");
        fs::write(&tmp, bytes)?;
        fs::rename(tmp, &file)?;
    }
    unsafe {
        #[link(name = "kernel32")]
        unsafe extern "system" {
            fn LoadLibraryW(path: *const u16) -> *mut std::ffi::c_void;
        }
        if LoadLibraryW(HSTRING::from(file.as_os_str()).as_ptr()).is_null() {
            return Err(std::io::Error::last_os_error().into());
        }
    }
    let _ = LOADED.set(());
    Ok(())
}

enum Action {
    Command(String, Value),
    Loaded,
    Navigate(String),
    Snapshot(Value),
    Checked(Result<Value>),
    Downloaded(Result<()>),
}
type Proxy = EventLoopProxy<Action>;
fn command(proxy: &Proxy, name: &str) {
    let _ = proxy.send_event(Action::Command(name.into(), Value::Null));
}
fn autorun(set: Option<bool>) -> Result<bool> {
    let key = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run");
    let name = w!("LumaCue");
    unsafe {
        let exists = RegGetValueW(
            HKEY_CURRENT_USER,
            key,
            name,
            RRF_RT_REG_SZ,
            None,
            None,
            None,
        )
        .is_ok();
        match set {
            Some(true) => {
                let line: Vec<u16> = format!("\"{}\" --tray\0", std::env::current_exe()?.display())
                    .encode_utf16()
                    .collect();
                RegSetKeyValueW(
                    HKEY_CURRENT_USER,
                    key,
                    name,
                    REG_SZ.0,
                    Some(line.as_ptr().cast()),
                    (line.len() * 2) as u32,
                )
                .ok()?;
            }
            Some(false) if exists => RegDeleteKeyValueW(HKEY_CURRENT_USER, key, name).ok()?,
            _ => {}
        }
        Ok(exists)
    }
}
struct Panel {
    view: WebView,
    window: Window,
    parked: Option<PhysicalPosition<i32>>,
}
impl Panel {
    fn park(&mut self) {
        if self.parked.is_some() {
            return;
        }
        if self.window.is_maximized() {
            self.window.set_maximized(false);
        }
        // A hidden WebView stops requestAnimationFrame. Keep the queue page
        // active outside the desktop while the tray owns the bot window.
        self.parked = Some(
            self.window
                .outer_position()
                .unwrap_or(PhysicalPosition::new(100, 100)),
        );
        let _ = self.view.evaluate_script("window.lumaCue?.('background')");
        self.window.set_focusable(false);
        let _ = self.window.set_skip_taskbar(true);
        self.window.set_minimized(false);
        self.window
            .set_outer_position(PhysicalPosition::new(-30000, -30000));
    }
    fn show(&mut self) {
        if let Some(pos) = self.parked.take() {
            self.window.set_outer_position(pos);
            self.window.set_focusable(true);
            let _ = self.window.set_skip_taskbar(false);
            let _ = self.view.evaluate_script("window.lumaCue?.('foreground')");
        }
        self.window.set_visible(true);
        self.window.set_minimized(false);
        self.window.set_focus();
        let _ = self.view.set_visible(true);
    }
}
struct Desktop {
    app: Shared,
    proxy: Proxy,
    url: String,
    accelerate: bool,
    settings: Option<Panel>,
    preview: Option<Panel>,
    bot: Option<Panel>,
    about: bool,
    first: bool,
    release: Value,
    busy: bool,
    ready: bool,
}
impl Desktop {
    fn send(&self, kind: &str, value: Value) {
        if let Some(p) = &self.settings {
            let _ = p
                .view
                .evaluate_script(&format!("receive('{kind}',{value})"));
        }
    }
    fn note(&self, msg: &str) {
        self.send("note", json!(msg))
    }
    fn open(&mut self, target: &EventLoopWindowTarget<Action>, kind: &str) -> Result<()> {
        #[cfg(target_env = "gnu")]
        load_webview()?;
        let (slot, title, width, height) = match kind {
            "bot" => (&mut self.bot, "Tearin Bot", 1160, 800),
            "preview" => (&mut self.preview, "Просмотр OBS", 540, 580),
            _ => (&mut self.settings, "Управление эфиром", 850, 750),
        };
        if let Some(p) = slot {
            p.show();
            if kind == "about" {
                self.send("about", Value::Null)
            }
            return Ok(());
        }
        let window = WindowBuilder::new()
            .with_title(format!("LumaCue · {title}"))
            .with_inner_size(LogicalSize::new(width, height))
            .with_window_icon(Icon::from_resource(1, None).ok())
            .with_visible(false)
            .build(target)?;
        let folder = PathBuf::from(std::env::var_os("LOCALAPPDATA").context("LOCALAPPDATA")?)
            .join("LumaCue/WebView");
        let mut context = WebContext::new(Some(folder));
        let mut builder = WebViewBuilder::new_with_web_context(&mut context)
            .with_new_window_req_handler(|_, _| NewWindowResponse::Deny);
        // WebViews share one profile and must use identical environment
        // options even when the settings window was created before the bot.
        let mut args = String::new();
        if !self.accelerate {
            args.push_str("--disable-gpu --disable-gpu-compositing ");
        }
        args.push_str("--disable-backgrounding-occluded-windows");
        builder = builder.with_additional_browser_args(&args);
        let proxy = self.proxy.clone();
        let view = match kind {
            "preview" => builder.with_url(&self.url).build(&window)?,
            "bot" => {
                self.first = true;
                let loaded = proxy.clone();
                let links = proxy.clone();
                builder
                    .with_url("https://tearin-bot.ru/")
                    .with_new_window_req_handler(move |url, _| {
                        if url.starts_with("https://") {
                            let _ = links.send_event(Action::Navigate(url));
                        }
                        NewWindowResponse::Deny
                    })
                    .with_navigation_handler(|url| url.starts_with("https://"))
                    .with_on_page_load_handler(move |event, url| {
                        if matches!(event, PageLoadEvent::Finished)
                            && url.starts_with("https://tearin-bot.ru/")
                        {
                            let _ = loaded.send_event(Action::Loaded);
                        }
                    })
                    .with_ipc_handler(move |req| {
                        if req.uri().scheme_str() == Some("https")
                            && req
                                .uri()
                                .authority()
                                .is_some_and(|a| a.as_str() == "tearin-bot.ru")
                            && req.body().len() <= 8192
                            && let Ok(v) = serde_json::from_str(req.body())
                        {
                            let _ = proxy.send_event(Action::Snapshot(v));
                        }
                    })
                    .build(&window)?
            }
            _ => {
                self.about = kind == "about";
                self.app.lock().unwrap().media.read();
                let html = include_str!("settings.html")
                    .replace("/*controls*/", include_str!("controls.json"));
                // NavigateToString starts a data navigation, then exposes about:blank.
                let first_navigation = std::cell::Cell::new(true);
                builder
                    .with_html(html)
                    .with_navigation_handler(move |_| first_navigation.replace(false))
                    .with_ipc_handler(move |req| {
                        if req.uri() == "about:blank"
                            && let Ok(v) = serde_json::from_str::<Value>(req.body())
                        {
                            let _ = proxy.send_event(Action::Command(
                                text(&v["action"]).into(),
                                v["data"].clone(),
                            ));
                        }
                    })
                    .build(&window)?
            }
        };
        *slot = Some(Panel {
            view,
            window,
            parked: None,
        });
        slot.as_mut().unwrap().show();
        Ok(())
    }
    fn players(&self) -> Value {
        let v = self.app.lock().unwrap().media.read();
        json!(
            v["sessions"]
                .as_array()
                .unwrap()
                .iter()
                .map(|s| text(&s["source_app_id"]))
                .collect::<std::collections::BTreeSet<_>>()
        )
    }
    fn handle(
        &mut self,
        event: Action,
        target: &EventLoopWindowTarget<Action>,
        flow: &mut ControlFlow,
    ) -> Result<()> {
        let (name, v) = match event {
            Action::Command(name, v) => (name, v),
            Action::Navigate(url) => {
                if let Some(panel) = &self.bot {
                    panel.view.load_url(&url)?
                }
                return Ok(());
            }
            Action::Loaded => {
                if let Some(panel) = &self.bot {
                    let script = include_str!("tearin.js")
                        .replace("/*bridge*/", include_str!("../TearinBridge/panel.js"))
                        .replace(
                            "/*startup*/",
                            if self.first { "'startup'" } else { "'restore'" },
                        );
                    self.first = false;
                    panel.view.evaluate_script(&script)?;
                    if panel.parked.is_some() {
                        panel
                            .view
                            .evaluate_script("window.lumaCue?.('background')")?;
                    }
                }
                return Ok(());
            }
            Action::Snapshot(v) => {
                let mut app = self.app.lock().unwrap();
                if let Err(e) = app.receive(v, true) {
                    app.queue.status = e.to_string();
                }
                return Ok(());
            }
            Action::Checked(result) => {
                self.busy = false;
                self.release = result?;
                if self.release.is_null() {
                    self.note("Установлена актуальная версия")
                } else {
                    self.note("Обновление доступно");
                    self.send("release", self.release.clone())
                }
                return Ok(());
            }
            Action::Downloaded(result) => {
                self.busy = false;
                result?;
                self.ready = true;
                self.note("Обновление загружено");
                self.send("confirm", Value::Null);
                return Ok(());
            }
        };
        match name.as_str() {
            "open" | "preview" | "bot" | "about" => self.open(target, &name)?,
            "ready" => {
                let mut fonts = vec![
                    "Inter",
                    "Segoe UI",
                    "Arial",
                    "Archivo",
                    "Montserrat",
                    "Roboto",
                    "IBM Plex Mono",
                    "Consolas",
                ]
                .into_iter()
                .map(String::from)
                .collect::<Vec<_>>();
                if let Ok(files) = fs::read_dir(data().join("fonts")) {
                    for f in files.flatten() {
                        let name = f.file_name().to_string_lossy().to_string();
                        if font_path(&name).is_some() {
                            fonts.push(name)
                        }
                    }
                }
                let cfg = self.app.lock().unwrap().cfg.clone();
                self.send(
                    "init",
                    json!({
                        "cfg":cfg,"defaults":defaults(),"players":self.players(),
                        "url":self.url,"fonts":fonts,"about":self.about,
                        "folder":data(),"version":VERSION,"autorun":autorun(None)?
                    }),
                );
            }
            "save" => {
                let cfg = &v["cfg"];
                save(cfg)?;
                let mut app = self.app.lock().unwrap();
                if app.cfg["REQUESTS"]["mode"] != cfg["REQUESTS"]["mode"]
                    || (app.cfg["REQUESTS"]["enabled"] == true
                        && cfg["REQUESTS"]["enabled"] != true)
                {
                    app.clear()
                }
                let restart = app.cfg["SERVER"] != cfg["SERVER"];
                app.visual = visual(cfg);
                app.cfg = cfg.clone();
                drop(app);
                if let Some(enabled) = v["autorun"].as_bool()
                    && (enabled || autorun(None)?)
                {
                    autorun(Some(enabled))?;
                }
                self.note(if restart {
                    "Сохранено. Перезапусти LumaCue для применения настроек сервера и графики."
                } else {
                    "Настройки сохранены"
                });
                if v["connect"] == true {
                    self.open(target, "bot")?
                }
            }
            "players" | "refresh" => self.send(&name, self.players()),
            "clear" => {
                let mut app = self.app.lock().unwrap();
                let App { queue, media, .. } = &mut *app;
                queue.reset(media);
                drop(app);
                self.note("Очередь сброшена")
            }
            "status" => {
                let app = self.app.lock().unwrap();
                let bot = &app.cfg["REQUESTS"];
                let feedback = app
                    .media
                    .controller
                    .as_ref()
                    .map(|c| c.status())
                    .unwrap_or_default();
                let status = if bot["enabled"] != true {
                    "Приём реквестов отключён".to_string()
                } else if allowed_players(bot).is_empty() {
                    "Выбери плеер для автопаузы и сохрани настройки".to_string()
                } else {
                    [app.queue.status.as_str(), feedback.as_str()]
                        .into_iter()
                        .filter(|s| !s.is_empty())
                        .collect::<Vec<_>>()
                        .join("\n")
                };
                drop(app);
                let status = if status.is_empty() {
                    "Ожидание заявок".to_string()
                } else {
                    status
                };
                self.send("status", json!(status))
            }
            "font" => {
                if let Some(file) = rfd::FileDialog::new()
                    .add_filter("Шрифты", &["ttf", "otf", "woff", "woff2"])
                    .pick_file()
                {
                    self.send("font", json!(import_font(&file)?))
                }
            }
            "copy" | "key" => {
                let value = if name == "key" {
                    text(&self.app.lock().unwrap().cfg["REQUESTS"]["token"]).to_owned()
                } else {
                    self.url.clone()
                };
                clipboard_win::set_clipboard_string(&value)
                    .map_err(|_| anyhow::anyhow!("Буфер обмена занят"))?;
                self.note("Скопировано");
            }
            "git" => open::that(HOME)?,
            "history" => open::that(format!("{HOME}/releases"))?,
            "issue" => open::that(format!("{HOME}/issues/new"))?,
            "license" => open::that(format!("{HOME}/blob/main/THIRD_PARTY.md"))?,
            "folder" => open::that(data())?,
            "notes" => self.send(
                "notes",
                json!(
                    include_str!("../CHANGELOG.md")
                        .split("\n## [")
                        .nth(1)
                        .unwrap_or("")
                        .split_once('\n')
                        .unwrap_or_default()
                        .1
                        .trim()
                ),
            ),
            "check" | "download" if !self.busy => {
                self.busy = true;
                self.ready = false;
                let proxy = self.proxy.clone();
                let release = self.release.clone();
                self.note(if name == "check" {
                    "Проверяю обновления…"
                } else {
                    "Скачиваю и проверяю SHA-256…"
                });
                thread::spawn(move || {
                    let result = if name == "check" {
                        Action::Checked(update::latest())
                    } else {
                        Action::Downloaded(update::download(&release))
                    };
                    let _ = proxy.send_event(result);
                });
            }
            "install" if self.ready => {
                update::install(&self.release)?;
                *flow = ControlFlow::Exit;
            }
            "exit" => *flow = ControlFlow::Exit,
            _ => {}
        }
        Ok(())
    }
}
pub fn run(app: Shared, url: String) -> Result<()> {
    let events = EventLoopBuilder::<Action>::with_user_event().build();
    let menu = Menu::new();
    for (id, label) in [
        ("open", "Настройки"),
        ("copy", "Копировать адрес OBS"),
        ("preview", "Просмотр виджета"),
        ("bot", "Панель Tearin Bot"),
        ("about", "Информация"),
        ("exit", "Выход"),
    ] {
        menu.append(&MenuItem::with_id(id, label, true, None))?;
    }
    let proxy = events.create_proxy();
    MenuEvent::set_event_handler(Some(Arc::new(move |event| command(&proxy, &event.id.0))));
    let proxy = events.create_proxy();
    TrayIconEvent::set_event_handler(Some(move |event| {
        if matches!(event, TrayIconEvent::DoubleClick { .. }) {
            command(&proxy, "open")
        }
    }));
    let tray = TrayIconBuilder::new()
        .with_menu(Box::new(menu))
        .with_tooltip(format!("LumaCue {VERSION}"))
        .with_icon(tray_icon::Icon::from_resource(1, None)?)
        .build()?;
    let accelerate = app.lock().unwrap().cfg["SERVER"]["hardware_acceleration"] != false;
    let mut ui = Desktop {
        app,
        url,
        proxy: events.create_proxy(),
        accelerate,
        settings: None,
        preview: None,
        bot: None,
        about: false,
        first: true,
        release: Value::Null,
        busy: false,
        ready: false,
    };
    if !std::env::args_os().any(|a| a == "--tray") {
        command(&ui.proxy, "open")
    }
    events.run(move |event, target, flow| {
        *flow = ControlFlow::Wait;
        match event {
            Event::UserEvent(action) => {
                if let Err(err) = ui.handle(action, target, flow) {
                    if ui.settings.is_some() {
                        ui.note(&err.to_string())
                    } else {
                        rfd::MessageDialog::new()
                            .set_title("LumaCue")
                            .set_description(err.to_string())
                            .show();
                    }
                }
            }
            Event::WindowEvent {
                window_id,
                event: WindowEvent::CloseRequested,
                ..
            } => {
                if let Some(p) = &mut ui.bot
                    && p.window.id() == window_id
                {
                    let connected = {
                        let app = ui.app.lock().unwrap();
                        let bot = &app.cfg["REQUESTS"];
                        bot["enabled"] == true && bot["mode"] == "Tearin Bot"
                    };
                    if connected {
                        p.park();
                    } else {
                        p.window.set_visible(false);
                        let _ = p.view.set_visible(false);
                    }
                }
                if ui
                    .settings
                    .as_ref()
                    .is_some_and(|p| p.window.id() == window_id)
                {
                    ui.settings = None
                }
                if ui
                    .preview
                    .as_ref()
                    .is_some_and(|p| p.window.id() == window_id)
                {
                    ui.preview = None
                }
            }
            Event::LoopDestroyed => {
                let _ = tray.set_visible(false);
                let mut app = ui.app.lock().unwrap();
                app.clear();
                let controller = app.media.controller.take();
                drop(app);
                if let Some(c) = controller {
                    c.finish()
                }
            }
            _ => {}
        }
    })
}
