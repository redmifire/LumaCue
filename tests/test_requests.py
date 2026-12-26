import configparser
import unittest
from unittest.mock import Mock, AsyncMock

from flask import Flask
from song_requests import SongRequests


class RequestsTest(unittest.TestCase):
    def setUp(self):
        manager = Mock()
        self.player = Mock(source_app_user_model_id="Spotify")
        status = self.player.get_playback_info.return_value.playback_status
        status.value = 4
        self.player.try_pause_async = AsyncMock(side_effect=lambda: setattr(status, "value", 5) or True)
        self.player.try_play_async = AsyncMock(return_value=True)
        manager.get_sessions.return_value = [Mock(source_app_user_model_id="Browser"), self.player]
        self.bot = SongRequests(Mock(request_async=AsyncMock(return_value=manager)))
        app = Flask(__name__)
        config = configparser.ConfigParser()
        config["REQUESTS"] = dict(enabled="true", player="Spotify", request_player="Browser",
                                  mode="HTTP", token="test", pause_on_enqueue="true")
        self.cfg = config["REQUESTS"]
        self.bot.register(app, lambda: config)
        self.client = app.test_client()

    def send(self, action, key, **values):
        response = self.client.post("/requests", data=dict(event=action, id=key, **values),
                                    headers={"Authorization": "Bearer test"})
        self.assertEqual(response.status_code, 200, response.data)

    def test_queue(self):
        self.send("enqueue", "1", user="Иван", title="A")
        self.player.try_pause_async.assert_awaited_once()
        self.send("enqueue", "2", user="Bob", title="B")
        self.send("start", "1")
        self.assertEqual(self.bot.overlay({"sessions": []})["song_request"]["requester"], "Иван")
        self.send("end", "1")
        self.player.try_play_async.assert_not_awaited()
        self.send("start", "2")
        self.send("end", "1")
        self.assertEqual(self.bot.active["user"], "Bob")
        self.send("end", "2")
        self.player.try_pause_async.assert_awaited_once()
        self.player.try_play_async.assert_awaited_once()
        self.assertIsNone(self.bot.active)

    def test_chat(self):
        self.send("enqueue", "a", user="Al", title="A")
        self.bot.follow_player("A", self.cfg)
        self.assertEqual(self.bot.active["user"], "Al")
        self.bot.follow_player(None, self.cfg)
        self.bot.stopped_at -= 5
        self.bot.follow_player(None, self.cfg)
        self.player.try_play_async.assert_awaited_once()

    def test_nightbot(self):
        item = {"_id": "a", "track": {"title": "A", "duration": 12}, "user": {"name": "Pat"}}
        self.bot.nightbot({"status": 200, "queue": [item]}, self.cfg)
        self.player.try_pause_async.assert_awaited_once()
        self.bot.nightbot({"status": 200, "queue": [], "_currentSong": item}, self.cfg)
        self.assertEqual(self.bot.active["user"], "Pat")
        self.bot.nightbot({"status": 200, "queue": []}, self.cfg)
        self.player.try_play_async.assert_awaited_once()

    def test_private_and_paused(self):
        self.assertEqual(self.client.post("/requests", json={"event": "clear"}).status_code, 403)
        self.player.get_playback_info.return_value.playback_status.value = 5
        self.send("start", "42", user="A", title="Song")
        self.send("clear", "42")
        self.player.try_play_async.assert_not_awaited()

    def test_tearin_bridge(self):
        self.cfg["mode"] = "Tearin Bot"
        def send(user="", title="", waiting=False):
            response = self.client.post("/tearin", json=dict(user=user, title=title, waiting=waiting),
                headers={"Authorization":"Bearer test", "Origin":"chrome-extension://test"})
            self.assertEqual(response.status_code, 200)

        self.assertEqual(self.client.post("/tearin", json={}).status_code, 403)
        reply = self.client.post("/tearin", json={"check":True}, headers={"Authorization":"Bearer test"})
        self.assertEqual(reply.json["bridge"], "tearin")
        self.assertIsNone(self.bot.tearin_seen)
        send(waiting=True)
        self.player.try_pause_async.assert_awaited_once()
        send("Alex", "First", True)
        first_id = self.bot.active["id"]
        send("Alex", "First")
        self.assertEqual(self.bot.active["id"], first_id)
        send()
        self.bot.check_tearin()
        self.player.try_play_async.assert_not_awaited()
        send("B", "Second")
        self.assertEqual(self.bot.overlay({"sessions":[]})["song_request"]["requester"], "B")
        send()
        self.assertNotIn("song_request", self.bot.overlay({"sessions":[]}))
        self.player.try_play_async.assert_not_awaited()
        self.bot.empty_since -= 4
        self.bot.check_tearin()
        self.assertIsNone(self.bot.active)
        self.player.try_play_async.assert_awaited_once()

    def test_resume_after_session_replacement(self):
        self.bot.tearin(dict(user="Alex", title="A", waiting=False), self.cfg)
        manager = self.bot.smtc.request_async.return_value
        manager.get_sessions.return_value = []
        self.bot.tearin(dict(user="", title="", waiting=False), self.cfg)
        self.bot.empty_since -= 4
        self.bot.check_tearin()
        replacement = Mock(source_app_user_model_id="Spotify")
        replacement.get_playback_info.return_value.playback_status.value = 5
        replacement.try_play_async = AsyncMock(side_effect=[False, True])
        manager.get_sessions.return_value = [replacement]
        self.bot.check_tearin()
        self.bot.check_tearin()
        self.bot.check_tearin()
        self.assertEqual(replacement.try_play_async.await_count, 2)
        self.player.try_play_async.assert_not_awaited()
        self.assertIsNone(self.bot.paused)

    def test_new_request_cancels_resume(self):
        self.bot.tearin(dict(user="Alex", title="A", waiting=False), self.cfg)
        self.player.get_playback_info.return_value.playback_status.value = 1
        self.bot.tearin(dict(user="", title="", waiting=False), self.cfg)
        self.bot.empty_since -= 4
        self.bot.check_tearin()
        self.assertIsNotNone(self.bot.resume_until)
        self.bot.tearin(dict(user="Bob", title="B", waiting=False), self.cfg)
        self.assertIsNone(self.bot.resume_until)
        self.bot.check_tearin()
        self.player.try_play_async.assert_not_awaited()

    def test_request_cover(self):
        data = dict(user="Alex", title="A", artist="Singer", waiting=False, cover="https://example.org/album.jpg")
        self.bot.tearin(data, self.cfg)
        self.assertEqual(self.bot.overlay({"sessions":[]})["song_request"]["media_properties"]["Artist"], "Singer")
        def artwork(sessions):
            return self.bot.overlay({"sessions": sessions})["song_request"]["media_properties"].get("Thumbnail")
        self.assertEqual(artwork([]), data["cover"])
        live = dict(source_app_id="Browser", playback_info={"PlaybackStatus": 4},
                    media_properties={"Thumbnail": "player"})
        self.assertEqual(artwork([live]), "player")
        self.bot.tearin(dict(user="Bob", title="B", waiting=False), self.cfg)
        self.assertIsNone(artwork([]))
        player = dict(source_app_id="Other", playback_info={"PlaybackStatus": 4},
                      media_properties={"Title":"B", "Artist":"Second", "Thumbnail":"new"})
        self.assertEqual(artwork([player]), "new")
        self.assertIsNone(artwork([dict(player, source_app_id="Spotify")]))

    def test_tearin_disconnect(self):
        self.bot.tearin(dict(user="Alex", title="A", waiting=False), self.cfg)
        self.bot.tearin_seen -= 91
        self.bot.check_tearin()
        self.assertIsNone(self.bot.active)
        self.player.try_play_async.assert_awaited_once()

    def test_tearin_pause_without_duration(self):
        data = dict(user="Alex", title="Song", waiting=False)
        self.bot.tearin(data, self.cfg)
        def status(sessions):
            return self.bot.overlay({"sessions":sessions})["song_request"]["playback_info"]["PlaybackStatus"]
        session = dict(source_app_id="Browser", playback_info={"PlaybackStatus":5}, media_properties={})
        self.assertEqual(status([session]), 5)
        self.cfg["request_player"] = ""
        self.bot.tearin(dict(data, title="Next song"), self.cfg)
        session["media_properties"]["Title"] = "Next song"
        self.assertEqual(status([session]), 5)
        self.assertEqual(status([dict(session, source_app_id="Spotify")]), 4)
        self.bot.tearin(dict(data, playing=False), self.cfg)
        session["playback_info"]["PlaybackStatus"] = 4
        self.assertEqual(status([session]), 5)
        self.player.try_play_async.assert_not_awaited()
        self.bot.tearin(dict(data, playing=True), self.cfg)
        self.assertEqual(status([]), 4)

    def test_tearin_player_timeline_and_seek(self):
        self.cfg["mode"] = "Tearin Bot"
        data = dict(user="Alex", title="Song", waiting=False, position=42.5, duration=180, playing=True)
        self.bot.tearin(data, self.cfg)
        result = self.bot.overlay({"sessions": []})["song_request"]
        self.assertEqual(result["timeline_properties"]["Position"], 42500)
        data.update(position=12, playing=False)
        self.bot.tearin(data, self.cfg)
        result = self.bot.overlay({"sessions": []})["song_request"]
        self.assertEqual(result["timeline_properties"]["Position"], 12000)
        self.assertEqual(result["playback_info"]["PlaybackStatus"], 5)
