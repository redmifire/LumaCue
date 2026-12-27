use crate::*;
use std::io::Read;
use std::sync::{
    OnceLock,
    atomic::{AtomicU64, Ordering},
    mpsc::{self, RecvTimeoutError, SyncSender},
};
use subtle::ConstantTimeEq;
use tiny_http::{Header, Method, Request, Response, Server};

// One bounded long-poll dispatcher for all OBS sources. Never wait in the
// two HTTP workers or hold the app lock while writing to a browser.
static REV: AtomicU64 = AtomicU64::new(1);
static NOTICES: OnceLock<SyncSender<Option<(Request, u64)>>> = OnceLock::new();
pub fn revision() -> u64 {
    REV.load(Ordering::Acquire)
}
pub fn changed() {
    REV.fetch_add(1, Ordering::Release);
    if let Some(tx) = NOTICES.get() {
        let _ = tx.try_send(None);
    }
}
fn start_notices() {
    let (tx, rx) = mpsc::sync_channel(32);
    if NOTICES.set(tx).is_err() {
        return;
    }
    thread::spawn(move || {
        let mut pending = Vec::new();
        let mut deadline = Instant::now();
        loop {
            if pending.is_empty() {
                deadline = Instant::now() + Duration::from_secs(15)
            }
            match rx.recv_timeout(deadline.saturating_duration_since(Instant::now())) {
                Ok(Some((req, _))) if pending.len() >= 16 => {
                    let _ = req.respond(Response::empty(503));
                }
                Ok(Some((req, rev))) => pending.push((req, rev)),
                Err(RecvTimeoutError::Disconnected) => break,
                _ => {}
            }
            let current = revision();
            let expired = Instant::now() >= deadline;
            for i in (0..pending.len()).rev() {
                if expired || pending[i].1 != current {
                    let (req, _) = pending.swap_remove(i);
                    let mut res = Response::from_string(current.to_string());
                    res.add_header(Header::from_bytes("Cache-Control", "no-store").unwrap());
                    res.add_header(Header::from_bytes("Access-Control-Allow-Origin", "*").unwrap());
                    let _ = req.respond(res);
                }
            }
        }
    });
}
fn header(req: &Request, name: &'static str) -> String {
    req.headers()
        .iter()
        .find(|h| h.field.equiv(name))
        .map(|h| h.value.as_str().to_string())
        .unwrap_or_default()
}
fn post(req: &mut Request, shared: &Shared, tearin: bool) -> u16 {
    let origin = header(req, "Origin");
    if !req.remote_addr().is_some_and(|p| p.ip().is_loopback())
        || !(origin.is_empty() || tearin && origin.starts_with("chrome-extension://"))
    {
        return 403;
    }
    if !matches!(req.body_length(), Some(1..=8192)) {
        return 413;
    }
    let mut body = Vec::new();
    if req.as_reader().take(8193).read_to_end(&mut body).is_err() {
        return 400;
    }
    let mut app = shared.lock().unwrap();
    let cfg = &app.cfg["REQUESTS"];
    let key = text(&cfg["token"]);
    if key.is_empty()
        || cfg["enabled"] != true
        || !(if tearin {
            cfg["mode"] == "Tearin Bot"
        } else {
            matches!(text(&cfg["mode"]), "HTTP" | "Chat + SMTC")
        })
        || !bool::from(
            header(req, "Authorization")
                .as_bytes()
                .ct_eq(format!("Bearer {key}").as_bytes()),
        )
    {
        return 403;
    }
    let value: Value =
        if header(req, "Content-Type").starts_with("application/x-www-form-urlencoded") {
            serde_urlencoded::from_bytes::<std::collections::HashMap<String, String>>(&body)
                .map(|m| json!(m))
                .unwrap_or_default()
        } else {
            serde_json::from_slice(&body).unwrap_or_default()
        };
    if tearin && value["check"] == true {
        return 200;
    }
    if app.receive(value, tearin).is_err() {
        return 400;
    }
    200
}
fn serve(mut req: Request, shared: &Shared) {
    let (path, query) = req.url().split_once('?').unwrap_or((req.url(), ""));
    if path == "/changes" && req.method() == &Method::Get {
        let rev = query.parse().unwrap_or(0);
        if let Err(
            mpsc::TrySendError::Full(Some((req, _)))
            | mpsc::TrySendError::Disconnected(Some((req, _))),
        ) = NOTICES.get().unwrap().try_send(Some((req, rev)))
        {
            let _ = req.respond(Response::empty(503));
        }
        return;
    }
    let tearin = path == "/tearin";
    if req.method() == &Method::Post && matches!(path, "/requests" | "/tearin") {
        let code = post(&mut req, shared, tearin);
        let body = if code == 200 {
            if tearin {
                json!({"ok":true,"bridge":"tearin"})
            } else {
                json!({"ok":true})
            }
        } else {
            json!({"ok":false})
        };
        let _ = req.respond(
            Response::from_string(body.to_string())
                .with_status_code(code)
                .with_header(Header::from_bytes("Content-Type", "application/json").unwrap()),
        );
        return;
    }
    let mut mime = "application/json";
    let mut cache = "no-store";
    let bytes = match path {
        "/" | "/widget" => {
            mime = "text/html; charset=utf-8";
            include_bytes!("../now-playing-lyrics.html").to_vec()
        }
        "/config" => shared.lock().unwrap().visual.to_string().into_bytes(),
        "/sessions" => {
            let snapshot = shared.lock().unwrap().media.read();
            let ids = snapshot["sessions"]
                .as_array()
                .unwrap()
                .iter()
                .map(|s| text(&s["source_app_id"]))
                .collect::<std::collections::BTreeSet<_>>();
            json!(ids).to_string().into_bytes()
        }
        "/now-playing" => shared
            .lock()
            .unwrap()
            .playing(!query.split('&').any(|p| p == "covers=url"))
            .to_string()
            .into_bytes(),
        "/font" => {
            let file = font_path(text(&shared.lock().unwrap().visual["font"]));
            mime = "application/octet-stream";
            file.and_then(|p| fs::read(p).ok()).unwrap_or_default()
        }
        _ if path.starts_with("/covers/") => {
            cache = "private, max-age=86400";
            let app = shared.lock().unwrap();
            app.media
                .pictures
                .lock()
                .unwrap()
                .iter()
                .find(|e| e.1 == path)
                .map(|e| {
                    mime = if e.2.starts_with(b"\x89PNG") {
                        "image/png"
                    } else {
                        "image/jpeg"
                    };
                    e.2.to_vec()
                })
                .unwrap_or_default()
        }
        _ => Vec::new(),
    };
    let code = if bytes.is_empty() { 404 } else { 200 };
    let mut res = Response::from_data(bytes).with_status_code(code);
    for (name, value) in [
        ("Content-Type", mime),
        ("Cache-Control", cache),
        ("Access-Control-Allow-Origin", "*"),
    ] {
        res.add_header(Header::from_bytes(name, value).unwrap())
    }
    let _ = req.respond(res);
}
pub fn start(host: &str, port: u16, app: Shared) -> Result<()> {
    start_notices();
    let server = Arc::new(
        Server::http((host, port))
            .map_err(|e| anyhow::anyhow!("Проверь адрес {host} и порт {port}. {e}"))?,
    );
    for _ in 0..2 {
        let (server, app) = (server.clone(), app.clone());
        thread::spawn(move || {
            media::init();
            for req in server.incoming_requests() {
                serve(req, &app)
            }
        });
    }
    Ok(())
}
