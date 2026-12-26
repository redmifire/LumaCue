use crate::*;
pub trait Player {
    fn control(&mut self, source: &str, resume: bool) -> Result<bool>;
    fn read(&mut self) -> Value;
}
impl Player for media::Media {
    fn control(&mut self, source: &str, resume: bool) -> Result<bool> {
        self.control(source, resume)
    }
    fn read(&mut self) -> Value {
        self.read()
    }
}

#[derive(Default)]
pub struct Queue {
    active: Option<Value>,
    pending: Vec<Value>,
    paused: Option<String>,
    retry: Option<Instant>,
    seen: Option<Instant>,
    empty: Option<Instant>,
    waiting: bool,
    stopped: Option<Instant>,
    live: String,
    last_player: String,
    pub status: String,
}
fn stamp() -> Value {
    json!(chrono::Utc::now().to_rfc3339())
}
fn valid_cover(url: &str) -> bool {
    url.len() <= 4096
        && url.starts_with("https://")
        && reqwest::Url::parse(url)
            .is_ok_and(|u| u.has_host() && u.username().is_empty() && u.password().is_none())
}
impl Queue {
    fn pause(&mut self, cfg: &Value, media: &mut impl Player) -> Result<()> {
        self.retry = None;
        let name = text(&cfg["player"]);
        if self.paused.is_none() && media.control(name, false)? {
            self.paused = Some(name.into())
        }
        Ok(())
    }
    fn resume(&mut self, media: &mut impl Player) {
        let Some(name) = &self.paused else { return };
        if media.control(name, true).unwrap_or(false) {
            self.paused = None;
            self.retry = None;
            self.status = "Музыка восстановлена".into()
        } else if self
            .retry
            .get_or_insert_with(Instant::now)
            .elapsed()
            .as_secs()
            >= 15
        {
            self.paused = None;
            self.retry = None;
            self.status = "Проверь плеер стримера".into()
        } else {
            self.status = "Возвращаю музыку…".into()
        }
    }
    pub fn clear(&mut self, media: &mut impl Player) {
        *self = Self {
            paused: self.paused.take(),
            retry: self.retry.take(),
            last_player: std::mem::take(&mut self.last_player),
            status: "Нет заявок".into(),
            ..Default::default()
        };
        self.resume(media)
    }
    pub fn event(&mut self, mut msg: Value, cfg: &Value, media: &mut impl Player) -> Result<()> {
        let action = text(&msg["event"]).to_owned();
        if action == "clear" {
            self.clear(media);
            return Ok(());
        }
        let id = text(&msg["id"]).to_owned();
        ensure!(!id.trim().is_empty() && id.len() <= 512, "id");
        let current = self.active.as_ref().is_some_and(|a| a["id"] == id);
        let index = self.pending.iter().position(|a| a["id"] == id);
        if action == "end" {
            if current {
                self.active = None;
            }
            if let Some(i) = index {
                self.pending.remove(i);
            }
            if self.pending.is_empty() && self.active.is_none() {
                self.clear(media)
            }
            return Ok(());
        }
        ensure!(matches!(action.as_str(), "enqueue" | "start"), "event");
        if current {
            return Ok(());
        }
        if let Some(i) = index {
            let mut merged = self.pending[i].clone();
            merged
                .as_object_mut()
                .unwrap()
                .extend(msg.as_object().unwrap().clone());
            msg = merged;
        }
        for k in ["user", "title", "artist"] {
            let value = text(&msg[k]).trim();
            ensure!(
                (k == "artist" || !value.is_empty()) && value.chars().count() <= 256,
                "{k}"
            );
            msg[k] = json!(value);
        }
        if let Some(d) = msg.get("duration") {
            ensure!(
                d.as_f64().is_some_and(|v| (0.0..=86400.).contains(&v)),
                "duration"
            );
        }
        if !valid_cover(text(&msg["cover"])) {
            msg["cover"] = Value::Null;
        }
        ensure!(
            action == "start" || index.is_some() || self.pending.len() < 500,
            "Очередь заполнена"
        );
        if action == "start" || cfg["pause_on_enqueue"] == true {
            self.pause(cfg, media)?;
        }
        if action == "enqueue" {
            if let Some(i) = index {
                self.pending[i] = msg
            } else {
                self.pending.push(msg)
            }
        } else {
            if let Some(i) = index {
                self.pending.remove(i);
            }
            msg["started"] = stamp();
            self.last_player = text(&cfg["request_player"]).into();
            self.active = Some(msg);
        }
        self.status = format!("В очереди {}", self.pending.len());
        Ok(())
    }
    pub fn tearin(&mut self, mut msg: Value, cfg: &Value, media: &mut impl Player) -> Result<()> {
        if msg["disconnect"] == true {
            self.clear(media);
            return Ok(());
        }
        ensure!(
            msg["user"].is_string() && msg["title"].is_string() && msg["waiting"].is_boolean(),
            "snapshot"
        );
        msg["user"] = json!(text(&msg["user"]).trim().trim_start_matches('@'));
        msg["title"] = json!(text(&msg["title"]).trim());
        self.seen = Some(Instant::now());
        self.waiting = msg["waiting"] == true;
        if msg["title"] == "" || msg["user"] == "" {
            self.active = None;
            if self.waiting {
                self.empty = None;
                if cfg["pause_on_enqueue"] == true {
                    self.pause(cfg, media)?
                }
                self.status = "Ожидание трека".into()
            } else {
                self.empty.get_or_insert_with(Instant::now);
            }
            return Ok(());
        }
        self.empty = None;
        if !self
            .active
            .as_ref()
            .is_some_and(|a| a["user"] == msg["user"] && a["title"] == msg["title"])
        {
            self.event(
                json!({"event":"start","id":token(),"user":msg["user"],"title":msg["title"]}),
                cfg,
                media,
            )?;
        } else {
            self.pause(cfg, media)?
        }
        let item = self.active.as_mut().unwrap();
        if msg["playing"].is_boolean() {
            item["playing"] = msg["playing"].clone();
        }
        if let (Some(p), Some(d)) = (msg["position"].as_f64(), msg["duration"].as_f64())
            && p >= 0.
            && p <= d
            && d <= 86400.
            && msg["playing"].is_boolean()
        {
            item["timeline"] = json!({"Position":(p*1000.) as u64,"EndTime":(d*1000.) as u64,"LastUpdatedTime":stamp()});
        }
        if valid_cover(text(&msg["cover"])) {
            item["cover"] = msg["cover"].clone()
        }
        if !text(&msg["artist"]).is_empty() {
            item["artist"] = msg["artist"].clone()
        }
        self.status = if item["playing"] == false {
            "Tearin Bot · пауза"
        } else {
            "Tearin Bot · играет"
        }
        .into();
        Ok(())
    }
    pub fn overlay(&mut self, v: &mut Value, cfg: &Value) {
        let sessions = v["sessions"].as_array_mut().unwrap();
        let Some(item) = &self.active else {
            if !self.last_player.is_empty() {
                if sessions.iter().any(|s| {
                    s["source_app_id"] == self.last_player
                        && s["playback_info"]["PlaybackStatus"] == 4
                }) {
                    sessions.retain(|s| s["source_app_id"] != self.last_player)
                } else {
                    self.last_player.clear()
                }
            }
            if self.waiting
                || self.empty.is_some()
                || self.paused.is_some()
                || !self.pending.is_empty()
            {
                v["request_idle"] = json!(true);
            }
            return;
        };
        let candidates: Vec<_> = sessions
            .iter()
            .filter(|s| {
                s["source_app_id"] != cfg["player"]
                    && (if self.last_player.is_empty() {
                        text(&s["media_properties"]["Title"]).trim().to_lowercase()
                            == text(&item["title"]).to_lowercase()
                    } else {
                        s["source_app_id"] == self.last_player
                    })
            })
            .collect();
        let live = candidates
            .first()
            .filter(|_| candidates.len() == 1)
            .copied();
        let fallback = || {
            let mut candidates = sessions.iter().filter(|s| {
                s["source_app_id"] != cfg["player"]
                    && s["playback_info"]["PlaybackStatus"] == 4
                    && text(&s["media_properties"]["Title"]).trim().to_lowercase()
                        == text(&item["title"]).to_lowercase()
                    && (text(&item["artist"]).is_empty()
                        || text(&item["artist"]).to_lowercase()
                            == text(&s["media_properties"]["Artist"]).to_lowercase())
            });
            let matched = candidates.next()?;
            candidates.next().is_none().then_some(matched)
        };
        let mut req = live
            .filter(|s| !self.last_player.is_empty() && s["playback_info"]["PlaybackStatus"] == 4)
            .cloned()
            .unwrap_or_else(|| {
                let timeline=item.get("timeline").cloned().unwrap_or_else(||json!({
                    "Position":0,
                    "EndTime":(item["duration"].as_f64().unwrap_or(0.)*1000.) as u64,
                    "LastUpdatedTime":item["started"]
                }));
                json!({
                    "source_app_id":"bot",
                    "media_properties":{"Title":item["title"],"Artist":item["artist"],"Thumbnail":item["cover"]},
                    "playback_info":{"PlaybackStatus":4},
                    "timeline_properties":timeline
                })
            });
        for (field, key) in [("Artist", "artist"), ("Thumbnail", "cover")] {
            if text(&req["media_properties"][field]).is_empty() {
                req["media_properties"][field] = fallback()
                    .map(|s| &s["media_properties"][field])
                    .filter(|x| !text(x).is_empty())
                    .unwrap_or(&item[key])
                    .clone();
            }
        }
        if item["playing"] == false
            || (cfg["mode"] == "Tearin Bot"
                && item["playing"].is_null()
                && live.is_some_and(|s| {
                    matches!(s["playback_info"]["PlaybackStatus"].as_i64(), Some(3 | 5))
                }))
        {
            req["playback_info"]["PlaybackStatus"] = json!(5);
        }
        req["requester"] = item["user"].clone();
        req["request_id"] = item["id"].clone();
        v["song_request"] = req;
    }
    pub fn tick(&mut self, cfg: &Value, media: &mut impl Player) -> Result<()> {
        if self.retry.is_some() {
            self.resume(media)
        }
        if self.seen.is_some_and(|t| t.elapsed().as_secs() > 90)
            || self.empty.is_some_and(|t| t.elapsed().as_secs() >= 3)
        {
            self.clear(media)
        }
        if cfg["mode"] != "Chat + SMTC" || self.pending.is_empty() && self.active.is_none() {
            return Ok(());
        }
        let v = media.read();
        let players: Vec<_> = v["sessions"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|s| s["source_app_id"] == cfg["request_player"])
            .collect();
        ensure!(players.len() <= 1, "Выбери отдельный плеер");
        if let Some(s) = players
            .first()
            .filter(|s| s["playback_info"]["PlaybackStatus"] == 4)
        {
            self.stopped = None;
            let name = text(&s["media_properties"]["Title"]).to_lowercase();
            if name == self.live || name.is_empty() {
                return Ok(());
            }
            if let Some(row) = self
                .pending
                .iter()
                .find(|r| {
                    let title = text(&r["title"]).to_lowercase();
                    title.contains(&name) || name.contains(&title)
                })
                .or(self.pending.first())
            {
                self.event(json!({"event":"start","id":row["id"]}), cfg, media)?;
            } else {
                self.clear(media);
                return Ok(());
            }
            self.live = name;
        } else if self.active.is_some()
            && self
                .stopped
                .get_or_insert_with(Instant::now)
                .elapsed()
                .as_secs()
                >= 4
        {
            self.active = None;
            self.live.clear();
            if self.pending.is_empty() {
                self.clear(media)
            }
        }
        Ok(())
    }
    pub fn nightbot(&mut self, v: Value, cfg: &Value, media: &mut impl Player) -> Result<()> {
        ensure!(v["status"] == 200 && v["queue"].is_array(), "Nightbot API");
        let mut current = false;
        self.pending.clear();
        for (playing, row) in v["queue"]
            .as_array()
            .unwrap()
            .iter()
            .map(|r| (false, r))
            .chain([(true, &v["_currentSong"])])
        {
            let user = &row["user"];
            let name = user["displayName"]
                .as_str()
                .or(user["name"].as_str())
                .unwrap_or("");
            if name.is_empty() {
                continue;
            }
            let song = &row["track"];
            current = playing;
            let item = json!({
                "event":if current{"start"}else{"enqueue"},
                "id":row["_id"], "user":name, "title":song["title"],
                "artist":song["artist"], "cover":song["thumbnail"],
                "duration":song["duration"].as_f64().unwrap_or(0.)
            });
            self.event(item, cfg, media)?;
        }
        if !current {
            self.active = None;
            if self.pending.is_empty() {
                self.clear(media)
            }
        }
        Ok(())
    }
}
