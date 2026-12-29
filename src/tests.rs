use super::*;
use queue::{Player, Queue};

#[test]
fn drop_obsolete_covers_when_tracks_change_or_players_close() {
    let media = media::Media::default();
    for url in ["old", "new", "paused"] {
        media.pictures.lock().unwrap().push_back((
            url.to_string(),
            url.to_string(),
            Arc::from([1u8]),
            Instant::now(),
        ));
    }
    media.retain_session_covers(&[
        json!({"media_properties":{"Thumbnail":"new"}}),
        json!({"media_properties":{"Thumbnail":"paused"}}),
    ]);
    let pictures = media.pictures.lock().unwrap();
    assert_eq!(pictures.len(), 2);
    assert_eq!(pictures[0].1, "new");
    assert_eq!(pictures[1].1, "paused");
    drop(pictures);
    media.retain_session_covers(&[]);
    assert!(media.pictures.lock().unwrap().is_empty());
}

#[derive(Default)]
struct FakePlayer {
    paused: bool,
    commands: Vec<bool>,
    title: String,
}
impl Player for FakePlayer {
    fn order(&mut self, players: Vec<String>) {
        assert_eq!(players, ["Streamer"]);
        if !self.paused {
            self.paused = true;
            self.commands.push(false)
        }
    }
    fn release(&mut self) {
        if self.paused && self.commands.last() == Some(&false) {
            self.paused = false;
            self.commands.push(true)
        }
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
fn tearin_preserves_id_and_seek_and_releases() -> Result<()> {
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
    q.clear(&mut p);
    q.tick(&cfg, &mut p)?;
    assert_eq!(p.commands, [false, true]);
    Ok(())
}
#[test]
fn repeated_order_and_clock_only_seek() -> Result<()> {
    let mut p = FakePlayer::default();
    let mut q = Queue::default();
    let cfg = requests();
    let mut msg =
        json!({"user":"Guest","title":"Test","waiting":false,"play_id":"1","position":18});
    q.tearin(msg.clone(), &cfg, &mut p)?;
    let first = snapshot(&mut q);
    assert_eq!(first["timeline_properties"]["Position"], 18000);
    q.tearin(msg.clone(), &cfg, &mut p)?;
    assert_eq!(
        first["timeline_properties"],
        snapshot(&mut q)["timeline_properties"]
    );
    msg["seek"] = json!(true);
    msg["position"] = json!(0);
    q.tearin(msg.clone(), &cfg, &mut p)?;
    let seek = snapshot(&mut q);
    assert_eq!(seek["request_id"], first["request_id"]);
    assert_eq!(seek["playback_info"]["Seek"], true);
    msg["play_id"] = json!("2");
    q.tearin(msg, &cfg, &mut p)?;
    assert_ne!(snapshot(&mut q)["request_id"], first["request_id"]);
    q.tearin(
        json!({"user":"","title":"","waiting":true,"switching":true}),
        &cfg,
        &mut p,
    )?;
    let mut v = json!({"sessions":[]});
    q.overlay(&mut v, &cfg);
    assert_eq!(v["request_switching"], true);
    assert!(v["song_request"].is_null());
    assert_eq!(p.commands, [false]);
    Ok(())
}
#[test]
fn tearin_fallback_freezes_during_pause() -> Result<()> {
    let mut p = FakePlayer::default();
    let mut q = Queue::default();
    let mut msg =
        json!({"user":"Guest","title":"Test","waiting":false,"playing":false,"position":16});
    q.tearin(msg.clone(), &requests(), &mut p)?;
    msg.as_object_mut().unwrap().remove("position");
    msg["playing"] = json!(true);
    q.tearin(msg, &requests(), &mut p)?;
    assert_eq!(snapshot(&mut q)["timeline_properties"]["Position"], 16000);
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

#[test]
fn legacy_selection_and_priority_exclude_request_source() {
    let mut cfg = requests();
    migrate_players(&mut cfg);
    assert_eq!(cfg["players"], json!(["Streamer"]));
    cfg["players"] = json!(["Zen", "Browser", "App", "Zen"]);
    assert_eq!(allowed_players(&cfg), ["Zen", "App"]);
}

#[test]
fn tearin_holds_across_long_switch_and_resumes_once_on_confirmed_end() -> Result<()> {
    let mut q = Queue::default();
    let mut p = FakePlayer::default();
    let cfg = requests();
    q.tearin(
        json!({"user":"Guest","title":"A","waiting":true}),
        &cfg,
        &mut p,
    )?;
    q.tearin(
        json!({"user":"","title":"","waiting":false,"switching":true}),
        &cfg,
        &mut p,
    )?;
    q.tick(&cfg, &mut p)?;
    q.tearin(
        json!({"user":"Guest","title":"B","waiting":false,"playing":false}),
        &cfg,
        &mut p,
    )?;
    q.tick(&cfg, &mut p)?;
    assert_eq!(p.commands, [false]);
    for _ in 0..2 {
        q.tearin(
            json!({"user":"Guest","title":"B","waiting":false,"finished":true}),
            &cfg,
            &mut p,
        )?;
    }
    assert_eq!(p.commands, [false, true]);
    Ok(())
}

#[test]
fn reset_ignores_stale_tearin_heartbeat_until_new_order() -> Result<()> {
    let mut q = Queue::default();
    let mut p = FakePlayer::default();
    let cfg = requests();
    let mut msg = json!({"user":"Guest","title":"A","play_id":"1","waiting":false,"playing":true});
    q.tearin(msg.clone(), &cfg, &mut p)?;
    q.reset(&mut p);
    q.tearin(msg.clone(), &cfg, &mut p)?;
    assert_eq!(p.commands, [false, true]);
    msg["play_id"] = json!("2");
    q.tearin(msg, &cfg, &mut p)?;
    assert_eq!(p.commands, [false, true, false]);
    Ok(())
}

#[test]
fn tearin_clock_preserves_sample_time_speed_and_pause() -> Result<()> {
    let mut p = FakePlayer::default();
    let mut q = Queue::default();
    let cfg = requests();
    let ts = chrono::Utc::now().timestamp_millis() - 375;
    let mut msg = json!({"user":"Guest","title":"Test","artist":"Singer","playing":true,"duration":200,
        "position":12.3456,"waiting":false,"observed_ms":ts,"rate":1.25});
    q.tearin(msg.clone(), &cfg, &mut p)?;
    let value = snapshot(&mut q);
    let clock = &value["timeline_properties"];
    assert_eq!(
        chrono::DateTime::parse_from_rfc3339(text(&clock["LastUpdatedTime"]))?.timestamp_millis(),
        ts
    );
    assert_eq!(clock["Position"], 12346);
    assert_eq!(value["playback_info"]["PlaybackRate"], 1.25);
    msg["position"] = json!(0);
    msg["rate"] = json!(1.0);
    msg["seek"] = json!(true);
    msg["observed_ms"] = json!(ts + 120000);
    msg["coarse"] = json!(true);
    q.tearin(msg, &cfg, &mut p)?;
    let after = snapshot(&mut q);
    assert_eq!(after["timeline_properties"]["Position"], 0);
    assert_ne!(
        after["timeline_properties"]["LastUpdatedTime"],
        clock["LastUpdatedTime"]
    );
    assert_eq!(after["playback_info"]["Seek"], true);
    assert_eq!(after["playback_info"]["Coarse"], true);
    Ok(())
}

#[test]
fn lyric_line_count_is_visible_in_obs_config() {
    let mut cfg = defaults();
    assert_eq!(visual(&cfg)["lyricsLines"], 5);
    for lines in 3..=7 {
        cfg["WIDGET"]["lyrics_lines"] = json!(lines);
        assert_eq!(visual(&cfg)["lyricsLines"], lines);
    }
}
