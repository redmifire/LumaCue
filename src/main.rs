#![windows_subsystem = "windows"]
use anyhow::{Context, Result, bail, ensure};
use serde_json::{Value, json};
use std::{
    fs,
    path::PathBuf,
    sync::{Arc, Mutex},
    thread,
    time::{Duration, Instant},
};
mod autopause;
mod desktop;
mod media;
mod profile;
mod queue;
mod server;
#[cfg(test)]
mod tests;
mod update;
use profile::*;
const VERSION: &str = env!("CARGO_PKG_VERSION");
const HOME: &str = "https://github.com/redmifire/LumaCue";
type Shared = Arc<Mutex<App>>;
struct App {
    cfg: Value,
    visual: Value,
    media: media::Media,
    queue: queue::Queue,
}
impl App {
    fn clear(&mut self) {
        self.queue.clear(&mut self.media)
    }
    fn receive(&mut self, v: Value, tearin: bool) -> Result<()> {
        let cfg = &self.cfg["REQUESTS"];
        ensure!(cfg["enabled"] == true, "Приём реквестов отключён");
        if tearin {
            ensure!(cfg["mode"] == "Tearin Bot", "Выбери Tearin Bot");
            self.queue.tearin(v, cfg, &mut self.media)
        } else {
            ensure!(
                matches!(text(&cfg["mode"]), "HTTP" | "Chat + SMTC"),
                "Режим HTTP отключён"
            );
            self.queue.event(v, cfg, &mut self.media)?;
            server::changed();
            Ok(())
        }
    }
    fn playing(&mut self, inline: bool) -> Value {
        let revision = server::revision();
        let mut v = self.media.read();
        v["revision"] = json!(revision);
        v["app_version"] = json!(VERSION);
        v["os"] = json!("Windows");
        self.queue.overlay(&mut v, &self.cfg["REQUESTS"]);
        if inline {
            use base64::{Engine, engine::general_purpose::STANDARD};
            let expand = |s: &mut Value| {
                let url = &mut s["media_properties"]["Thumbnail"];
                if let Some(pic) = self
                    .media
                    .pictures
                    .lock()
                    .unwrap()
                    .iter()
                    .find(|e| *url == e.1)
                {
                    let mime = if pic.2.starts_with(b"\x89PNG") {
                        "png"
                    } else {
                        "jpeg"
                    };
                    *url = json!(format!(
                        "data:image/{mime};base64,{}",
                        STANDARD.encode(&pic.2)
                    ));
                }
            };
            for s in v["sessions"].as_array_mut().unwrap() {
                expand(s)
            }
            if let Some(req) = v.get_mut("song_request") {
                expand(req)
            }
        }
        v
    }
}
fn monitor(shared: Shared) {
    media::init();
    let mut client = None;
    loop {
        thread::sleep(Duration::from_secs(1));
        let cfg = {
            let mut app = shared.lock().unwrap();
            let App {
                cfg, media, queue, ..
            } = &mut *app;
            let bot = &cfg["REQUESTS"];
            if let Err(e) = queue.tick(bot, media) {
                queue.status = e.to_string()
            }
            if bot["mode"] != "Nightbot" || bot["enabled"] != true {
                client = None;
                continue;
            }
            bot.clone()
        };
        let response = (|| -> Result<Value> {
            if client.is_none() {
                client = Some(
                    reqwest::blocking::Client::builder()
                        .timeout(Duration::from_secs(6))
                        .build()?,
                );
            }
            Ok(client
                .as_ref()
                .unwrap()
                .get("https://api.nightbot.tv/1/song_requests/queue")
                .bearer_auth(text(&cfg["nightbot_token"]))
                .send()?
                .error_for_status()?
                .json()?)
        })();
        {
            let mut app = shared.lock().unwrap();
            let App {
                cfg: current,
                media,
                queue,
                ..
            } = &mut *app;
            if cfg == current["REQUESTS"]
                && let Err(e) = response.and_then(|v| queue.nightbot(v, &cfg, media))
            {
                queue.status = e.to_string();
            }
        }
        thread::sleep(Duration::from_secs(2))
    }
}
fn run() -> Result<()> {
    use windows::{
        Win32::{
            Foundation::{ERROR_ALREADY_EXISTS, GetLastError},
            System::Threading::CreateMutexW,
        },
        core::w,
    };
    if std::env::args_os().nth(1).is_some_and(|s| s == "--install") {
        return update::replace();
    }
    unsafe {
        let _instance = CreateMutexW(None, false, w!("Local\\LumaCue.Desktop"))?;
        ensure!(
            GetLastError() != ERROR_ALREADY_EXISTS,
            "LumaCue уже работает. Открой настройки через трей."
        );
    }
    let cfg = load()?;
    let port = port(&cfg);
    let host = text(&cfg["SERVER"]["host"]).to_owned();
    rayon::ThreadPoolBuilder::new()
        .num_threads(thread::available_parallelism()?.get())
        .start_handler(|_| media::init())
        .build_global()?;
    let app = Arc::new(Mutex::new(App {
        visual: visual(&cfg),
        cfg,
        media: media::Media::start(),
        queue: Default::default(),
    }));
    server::start(&host, port, app.clone())?;
    let copy = app.clone();
    thread::spawn(move || monitor(copy));
    update::cleanup();
    if data().join("Upgrade.exe").exists() {
        thread::spawn(|| {
            thread::sleep(Duration::from_secs(6));
            let _ = fs::remove_file(data().join("Upgrade.exe"));
        });
    }
    desktop::run(app, format!("http://127.0.0.1:{port}/widget"))
}
fn main() {
    if let Err(e) = run() {
        let _ = fs::write(data().join("lumacue-error.log"), format!("{e:#}"));
        rfd::MessageDialog::new()
            .set_title("LumaCue")
            .set_description(format!("{e:#}"))
            .show();
    }
}
