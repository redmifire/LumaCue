use crate::*;
use rayon::prelude::*;
use sha2::{Digest, Sha256};
use std::collections::VecDeque;
use std::sync::mpsc::{SyncSender, sync_channel};
use windows::{
    Media::Control::{
        GlobalSystemMediaTransportControlsSession as Session,
        GlobalSystemMediaTransportControlsSessionManager as Manager,
    },
    Storage::Streams::DataReader,
};

type Pictures = Arc<Mutex<VecDeque<(String, String, Arc<[u8]>, Instant)>>>;

#[derive(Default)]
pub struct Media {
    pub controller: Option<autopause::Controller>,
    manager: Option<Manager>,
    pub pictures: Pictures,
    snapshot: Arc<Mutex<Value>>,
    wake: Option<SyncSender<()>>,
}
pub fn init() {
    unsafe {
        let _ = windows::Win32::System::WinRT::RoInitialize(
            windows::Win32::System::WinRT::RO_INIT_MULTITHREADED,
        );
    }
}
fn source(s: &Session) -> String {
    s.SourceAppUserModelId().unwrap_or_default().to_string()
}
fn jumped(prev: &Value, next: &Value) -> bool {
    let a = &prev["timeline_properties"];
    let b = &next["timeline_properties"];
    if a["Position"] == b["Position"] {
        return false;
    }
    let at = |t: &Value| {
        chrono::DateTime::parse_from_rfc3339(text(&t["LastUpdatedTime"]))
            .ok()
            .map(|t| t.timestamp_millis())
    };
    let delta = b["Position"].as_f64().unwrap_or(0.) - a["Position"].as_f64().unwrap_or(0.);
    let elapsed = match (at(a), at(b)) {
        (Some(t1), Some(t2)) if prev["playback_info"]["PlaybackStatus"] == 4 => {
            (t2 - t1) as f64 * prev["playback_info"]["PlaybackRate"].as_f64().unwrap_or(1.)
        }
        _ => 0.,
    };
    (delta - elapsed).abs() >= 1500.
}
impl Media {
    pub fn start() -> Self {
        // Coalesce simultaneous OBS clients. Only one batch publishes at a time,
        // so an older batch cannot replace a newer snapshot.
        let (wake, requests) = sync_channel(1);
        let reader = Self {
            controller: Some(autopause::Controller::start()),
            snapshot: Arc::new(Mutex::new(json!({"sessions":[]}))),
            wake: Some(wake),
            ..Default::default()
        };
        let mut worker = Self {
            pictures: reader.pictures.clone(),
            snapshot: reader.snapshot.clone(),
            ..Default::default()
        };
        thread::spawn(move || {
            init();
            let mut last = None::<Instant>;
            while requests.recv().is_ok() {
                if last.is_some_and(|t| t.elapsed() < Duration::from_millis(300)) {
                    continue;
                }
                let value = worker.collect().unwrap_or_else(|_| {
                    worker.manager = None;
                    json!({"sessions":[]})
                });
                let mut old = worker.snapshot.lock().unwrap();
                let changed = old["current_session_id"] != value["current_session_id"]
                    || old["sessions"].as_array().unwrap().len()
                        != value["sessions"].as_array().unwrap().len()
                    || value["sessions"]
                        .as_array()
                        .unwrap()
                        .iter()
                        .enumerate()
                        .any(|(i, s)| {
                            let prev = &old["sessions"][i];
                            prev["source_app_id"] != s["source_app_id"]
                                || prev["media_properties"]["Title"]
                                    != s["media_properties"]["Title"]
                                || prev["playback_info"]["PlaybackStatus"]
                                    != s["playback_info"]["PlaybackStatus"]
                                || jumped(prev, s)
                        });
                worker.retain_session_covers(value["sessions"].as_array().unwrap());
                *old = value;
                last = Some(Instant::now());
                if changed {
                    server::changed()
                }
            }
        });
        reader
    }
    pub(crate) fn retain_session_covers(&self, sessions: &[Value]) {
        self.pictures.lock().unwrap().retain(|(_, url, _, _)| {
            sessions
                .iter()
                .any(|s| s["media_properties"]["Thumbnail"] == *url)
        });
    }
    fn manager(&mut self) -> Result<Manager> {
        if self.manager.is_none() {
            self.manager = Some(Manager::RequestAsync()?.join()?);
        }
        Ok(self.manager.clone().unwrap())
    }
    fn cover(
        &self,
        key: String,
        info: &windows::Media::Control::GlobalSystemMediaTransportControlsSessionMediaProperties,
    ) -> Result<String> {
        if let Some(entry) = self
            .pictures
            .lock()
            .unwrap()
            .iter()
            .find(|e| e.0 == key && e.3.elapsed().as_secs() < 15)
        {
            return Ok(entry.1.clone());
        }
        let stream = info.Thumbnail()?.OpenReadAsync()?.join()?;
        let size = stream.Size()?;
        ensure!((1..=10_000_000).contains(&size), "cover size");
        let reader = DataReader::CreateDataReader(&stream.GetInputStreamAt(0)?)?;
        ensure!(
            reader.LoadAsync(size as u32)?.join()? as u64 == size,
            "cover incomplete"
        );
        let mut buf = vec![0; size as usize];
        reader.ReadBytes(&mut buf)?;
        let url = format!("/covers/{:x}", Sha256::digest(&buf));
        let mut pictures = self.pictures.lock().unwrap();
        pictures.retain(|e| e.0 != key);
        pictures.push_back((key, url.clone(), buf.into(), Instant::now()));
        while pictures.len() > 8 || pictures.iter().map(|e| e.2.len()).sum::<usize>() > 12_000_000 {
            pictures.pop_front();
        }
        Ok(url)
    }
    fn describe(&self, s: Session) -> Result<Value> {
        let id = source(&s);
        let media = s.TryGetMediaPropertiesAsync()?.join()?;
        let mut props = json!({
            "Title": media.Title()?.to_string(),
            "Artist": media.Artist()?.to_string(),
            "AlbumTitle": media.AlbumTitle()?.to_string(),
            "AlbumArtist": media.AlbumArtist()?.to_string(),
            "Subtitle": media.Subtitle()?.to_string(),
            "TrackNumber": media.TrackNumber()?,
            "AlbumTrackCount": media.AlbumTrackCount()?,
            "Genres": media.Genres().map(|v|v.into_iter().map(|g|g.to_string()).collect::<Vec<_>>()).unwrap_or_default()
        });
        props["Thumbnail"] = json!(self.cover(format!("{id}{props}"), &media).ok());
        let t = s.GetTimelineProperties()?;
        let ts = t.LastUpdatedTime()?.UniversalTime / 10000 - 11644473600000;
        let info = s.GetPlaybackInfo()?;
        Ok(json!({
            "source_app_id":id,
            "media_properties":props,
            "timeline_properties":{
                "Position":t.Position()?.Duration/10000,
                "StartTime":t.StartTime()?.Duration/10000,
                "EndTime":t.EndTime()?.Duration/10000,
                "MinSeekTime":t.MinSeekTime()?.Duration/10000,
                "MaxSeekTime":t.MaxSeekTime()?.Duration/10000,
                "LastUpdatedTime":chrono::DateTime::from_timestamp_millis(ts).map(|d|d.to_rfc3339())
            },
            "playback_info":{
                "PlaybackStatus":info.PlaybackStatus()?.0,
                "PlaybackRate":info.PlaybackRate().and_then(|r|r.Value()).unwrap_or(1.),
                "PlaybackType":info.PlaybackType().and_then(|r|r.Value()).map(|x|x.0).unwrap_or_default(),
                "IsShuffleActive":info.IsShuffleActive().and_then(|r|r.Value()).unwrap_or(false),
                "AutoRepeatMode":info.AutoRepeatMode().and_then(|r|r.Value()).map(|x|x.0).unwrap_or_default()
            }
        }))
    }
    fn collect(&mut self) -> Result<Value> {
        let mgr = self.manager()?;
        let sources = mgr.GetSessions()?.into_iter().collect::<Vec<_>>();
        let sessions = if sources.len() < 2 {
            sources
                .into_iter()
                .filter_map(|s| self.describe(s).ok())
                .collect::<Vec<_>>()
        } else {
            sources
                .into_par_iter()
                .filter_map(|s| self.describe(s).ok())
                .collect()
        };
        Ok(
            json!({"sessions":sessions,"current_session_id":mgr.GetCurrentSession().ok().as_ref().map(source)}),
        )
    }
    pub fn read(&mut self) -> Value {
        if let Some(tx) = &self.wake {
            let _ = tx.try_send(());
        }
        self.snapshot.lock().unwrap().clone()
    }
}
