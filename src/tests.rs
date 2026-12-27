use super::*;
use queue::{Player, Queue};

#[derive(Default)]
struct FakePlayer {
    paused: bool,
    commands: Vec<bool>,
    title: String,
    offline: bool,
}
impl Player for FakePlayer {
    fn control(&mut self, source: &str, resume: bool) -> Result<bool> {
        assert_eq!(source, "Streamer");
        if self.offline || resume != self.paused {
            return Ok(false);
        }
        self.paused = !resume;
        self.commands.push(resume);
        Ok(true)
    }
    fn read(&mut self) -> Value {
        json!({"sessions":[{"source_app_id":"Browser","media_properties":{"Title":self.title},"playback_info":{"PlaybackStatus":4}}]})
    }
}
fn requests() -> Value {
    json!({"player":"Streamer","request_player":"Browser","pause_on_enqueue":true,"mode":"Tearin Bot"})
}
fn snapshot(q: &mut Queue) -> Value {
    let mut v = json!({"sessions":[]});
    q.overlay(&mut v, &requests());
    v["song_request"].clone()
}
#[test]
fn ordered_requests_resume_only_after_last_end() -> Result<()> {
    let mut p = FakePlayer::default();
    let mut q = Queue::default();
    for id in ["A", "B"] {
        q.event(
            json!({"event":"enqueue","id":id,"user":id,"title":"Title"}),
            &requests(),
            &mut p,
        )?;
    }
    for id in ["A", "B"] {
        q.event(json!({"event":"start","id":id}), &requests(), &mut p)?;
        assert_eq!(snapshot(&mut q)["requester"], id);
        assert!(p.paused);
        q.event(json!({"event":"end","id":id}), &requests(), &mut p)?;
    }
    assert_eq!(p.commands, [false, true]);
    Ok(())
}
#[test]
fn tearin_pauses_before_metadata_arrives() -> Result<()> {
    for enabled in [true, false] {
        let mut p = FakePlayer::default();
        let mut q = Queue::default();
        let mut cfg = requests();
        cfg["pause_on_enqueue"] = json!(enabled);
        q.tearin(json!({"waiting":true,"title":"","user":""}), &cfg, &mut p)?;
        assert_eq!(p.paused, enabled);
        q.tearin(
            json!({"waiting":false,"title":"A","user":"Alice"}),
            &cfg,
            &mut p,
        )?;
        assert_eq!(p.commands, [false]);
        q.clear(&mut p);
        assert_eq!(p.commands, [false, true]);
    }
    Ok(())
}
#[test]
fn tearin_preserves_id_and_seek_and_retries_resume() -> Result<()> {
    let mut p = FakePlayer::default();
    let mut q = Queue::default();
    let cfg = requests();
    let mut msg = json!({"user":"@Viewer","title":"Test","artist":"Singer","playing":true,"duration":130,"position":42.5,"waiting":false,"cover":"https://example.org/a.png"});
    q.tearin(msg.clone(), &cfg, &mut p)?;
    let first = snapshot(&mut q);
    assert_eq!(first["timeline_properties"]["Position"], 42500);
    assert_eq!(first["media_properties"]["Thumbnail"], msg["cover"]);
    msg["position"] = json!(12);
    msg["playing"] = json!(false);
    q.tearin(msg, &cfg, &mut p)?;
    let pause = snapshot(&mut q);
    assert_eq!(pause["request_id"], first["request_id"]);
    assert_eq!(pause["timeline_properties"]["Position"], 12000);
    assert_eq!(pause["playback_info"]["PlaybackStatus"], 5);
    q.tearin(json!({"user":"","title":"","waiting":false}), &cfg, &mut p)?;
    q.tick(&cfg, &mut p)?;
    assert!(p.paused);
    p.offline = true;
    q.clear(&mut p);
    p.offline = false;
    q.tick(&cfg, &mut p)?;
    assert_eq!(p.commands, [false, true]);
    Ok(())
}
#[test]
fn existing_pause_is_respected() -> Result<()> {
    let mut p = FakePlayer {
        paused: true,
        ..Default::default()
    };
    let mut q = Queue::default();
    q.tearin(
        json!({"user":"Guest","title":"Sound","waiting":false}),
        &requests(),
        &mut p,
    )?;
    q.clear(&mut p);
    assert!(p.commands.is_empty());
    Ok(())
}
#[test]
fn chat_matches_player_title() -> Result<()> {
    let mut p = FakePlayer {
        title: "Selected".into(),
        ..Default::default()
    };
    let mut cfg = requests();
    cfg["mode"] = json!("Chat + SMTC");
    let mut q = Queue::default();
    for title in ["Other", "Selected"] {
        q.event(
            json!({"event":"enqueue","id":title,"user":title,"title":title}),
            &cfg,
            &mut p,
        )?;
    }
    q.tick(&cfg, &mut p)?;
    assert_eq!(snapshot(&mut q)["requester"], "Selected");
    Ok(())
}
#[test]
fn nightbot_follows_queue() -> Result<()> {
    let mut p = FakePlayer::default();
    let mut q = Queue::default();
    let track = json!({"_id":"a","track":{"title":"Title"},"user":{"name":"Viewer"}});
    q.nightbot(json!({"status":200,"queue":[track]}), &requests(), &mut p)?;
    q.nightbot(
        json!({"status":200,"queue":[],"_currentSong":track}),
        &requests(),
        &mut p,
    )?;
    assert_eq!(snapshot(&mut q)["requester"], "Viewer");
    q.nightbot(json!({"status":200,"queue":[]}), &requests(), &mut p)?;
    assert_eq!(p.commands, [false, true]);
    Ok(())
}
#[test]
fn widget_has_no_private_fields() {
    let mut cfg = defaults();
    cfg["REQUESTS"]["token"] = json!("private");
    let v = visual(&cfg);
    assert!(v["lyricsScale"].is_number() && v["titleScale"].is_number());
    assert!(!v.to_string().contains("private"));
    assert!(font_path("../settings.ini").is_none());
    assert!(font_path("../test.ttf").is_none());
}
