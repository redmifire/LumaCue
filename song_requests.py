"""Local bot events. The bot owns playback and the order of its queue."""
import asyncio
import datetime
import hmac
import json
import threading
import time
import http.client
import math
from urllib.parse import urlsplit

from flask import jsonify, request


class SongRequests:
    def __init__(self, smtc):
        self.smtc = smtc
        self.lock = threading.RLock()
        self.active = None
        self.paused = None
        self.resume_until = None
        self.pending = {}
        self.live_title = None
        self.stopped_at = None
        self.status = "Нет заявок"
        self.stop = threading.Event()
        self.tearin_seen = self.empty_since = None
        self.request_player = None

    async def pause(self, source):
        manager = await self.smtc.request_async()
        matches = [s for s in manager.get_sessions()
                   if s.source_app_user_model_id == source]
        if len(matches) > 1:
            raise ValueError("Несколько сеансов одного плеера. Выберите отдельное приложение.")
        if matches and matches[0].get_playback_info().playback_status.value == 4:
            if not await matches[0].try_pause_async():
                raise ValueError("Плеер отклонил паузу")
            self.paused = source

    async def resume(self):
        # Windows can replace a session while the streamer is paused.
        manager = await self.smtc.request_async()
        matches = [s for s in manager.get_sessions() if s.source_app_user_model_id == self.paused]
        if len(matches) != 1:
            return False
        session = matches[0]
        status = session.get_playback_info().playback_status
        if status and status.value == 4:
            return True
        if status and status.value in (3, 5):
            return await session.try_play_async()
        return False

    def restore_music(self):
        if self.paused is None:
            return
        now = time.monotonic()
        if self.resume_until is None:
            self.resume_until = now + 15
        if now <= self.resume_until:
            try:
                if asyncio.run(self.resume()):
                    self.paused = self.resume_until = None
                    return
            except (OSError, RuntimeError):
                # The media session can disappear between enumeration and play.
                pass
            self.status = "Повторяю запуск музыки стримера"
        else:
            self.paused = self.resume_until = None
            self.status = "Не удалось вернуть музыку · проверьте плеер"

    def clear(self):
        with self.lock:
            self.pending.clear()
            self.active = None
            self.live_title = self.stopped_at = None
            self.tearin_seen = self.empty_since = None
            self.status = "Нет заявок"
            self.restore_music()

    def tearin(self, data, cfg):
        """A snapshot from the selected Tearin tab, including an optional waiting list."""
        user, title, waiting = (data.get(k) for k in ("user", "title", "waiting"))
        if not isinstance(waiting, bool) or not all(isinstance(s, str) and len(s) <= 256 for s in (user, title)):
            raise ValueError("Invalid snapshot")
        user, title = user.strip().lstrip("@"), title.strip()
        now = time.monotonic()
        self.tearin_seen = now
        if not waiting and (not user or not title):
            self.active = None
            if self.empty_since is None:
                self.empty_since = now
            # A brief empty render between two songs must not resume the streamer.
            self.check_tearin()
            return
        self.empty_since = None
        self.resume_until = None
        if not user or not title:
            if not self.paused and cfg.getboolean("pause_on_enqueue"):
                asyncio.run(self.pause(cfg["player"]))
            self.active = None
            self.status = "Tearin Bot · ожидание трека"
            return
        if not self.active or (user, title) != (self.active["user"], self.active["title"]):
            self.event(dict(event="start", id=f"tearin-{time.monotonic_ns()}", user=user, title=title), cfg)
        elif self.paused is None:
            asyncio.run(self.pause(cfg["player"]))
        position, duration, playing = (data.get(k) for k in ("position", "duration", "playing"))
        if isinstance(playing, bool):
            self.active["playing"] = playing
        if (self.active and isinstance(position, (int, float)) and not isinstance(position, bool)
                and isinstance(duration, (int, float)) and not isinstance(duration, bool)
                and math.isfinite(position) and math.isfinite(duration)
                and 0 <= position <= duration <= 86400 and isinstance(playing, bool)):
            self.active["timeline"] = {"Position": int(position * 1000), "EndTime": int(duration * 1000),
                                       "LastUpdatedTime": datetime.datetime.now(datetime.timezone.utc).isoformat()}
        self.active["streamer"] = cfg["player"]
        artist = data.get("artist")
        if isinstance(artist, str) and artist.strip():
            self.active["artist"] = artist.strip()[:256]
        cover = data.get("cover")
        if cover:
            self.active["cover"] = self.cover_url(cover)
        self.status = "Tearin Bot · пауза" if self.active.get("playing") is False else "Tearin Bot · играет"

    @staticmethod
    def cover_url(value):
        if isinstance(value, str) and len(value) <= 2048 and value.startswith("https://"):
            try:
                url = urlsplit(value)
                if url.hostname and url.username is None:
                    return value
            except ValueError:
                pass
        return None

    def check_tearin(self):
        with self.lock:
            if self.tearin_seen is None:
                self.status = "Tearin Bot · подключите панель"
            elif time.monotonic() - self.tearin_seen > 90:
                self.clear()
                self.status = "Tearin Bot · связь потеряна"
            elif self.empty_since is not None and time.monotonic() - self.empty_since >= 3:
                self.active = None
                self.status = "Tearin Bot · очередь пуста"
                self.restore_music()

    def nightbot(self, result, cfg):
        if not isinstance(result.get("queue"), list) or result.get("status") != 200:
            raise ValueError("Nightbot API")
        # A playlist item without a requesting user isn't a viewer request.
        def parse(row):
            user = row.get("user") or {}
            name = user.get("displayName") or user.get("name")
            if not name:
                return None
            track = row["track"]
            return dict(id=row["_id"], user=name, title=track["title"],
                        artist=track.get("artist") or "", duration=track.get("duration") or 0,
                        cover=track.get("thumbnail"))

        current = parse(result.get("_currentSong") or {})
        waiting = [item for row in result["queue"] if (item := parse(row))]
        for item in waiting:
            self.event(dict(item, event="enqueue"), cfg)
        if current:
            self.event(dict(current, event="start"), cfg)
        ids = {item["id"] for item in waiting}
        for key in set(self.pending) - ids:
            self.event(dict(id=key, event="end"), cfg)
        if self.active and not current:
            self.event(dict(id=self.active["id"], event="end"), cfg)

    async def read_player(self, source):
        manager = await self.smtc.request_async()
        matches = [s for s in manager.get_sessions() if s.source_app_user_model_id == source]
        if len(matches) > 1:
            raise ValueError("Несколько сеансов реквестов")
        if matches:
            session = matches[0]
            status = session.get_playback_info().playback_status.value
            if status == 4:
                media = await session.try_get_media_properties_async()
                if media and media.title:
                    return media.title
            if status == 5:
                return False
        return None

    def follow_player(self, title, cfg):
        if not title:
            if self.active:
                if self.stopped_at is None:
                    self.stopped_at = time.monotonic()
                elif time.monotonic() - self.stopped_at >= 4:
                    self.event(dict(event="end", id=self.active["id"]), cfg)
                    self.live_title = None
            return
        self.stopped_at = None
        if self.live_title == title:
            return
        self.live_title = title
        if self.pending:
            key = next((k for k, item in self.pending.items()
                        if title.casefold() in item["title"].casefold()
                        or item["title"].casefold() in title.casefold()), next(iter(self.pending)))
            self.event(dict(event="start", id=key), cfg)
        elif self.active:
            self.event(dict(event="end", id=self.active["id"]), cfg)

    def monitor(self, load_settings):
        while not self.stop.wait(1):
            try:
                cfg = load_settings()["REQUESTS"]
                with self.lock:
                    if self.resume_until is not None and self.empty_since is None:
                        self.status = "Нет заявок"
                        self.restore_music()
                        if self.resume_until is not None:
                            continue
                if not cfg.getboolean("enabled"):
                    continue
                mode = cfg["mode"]
                if mode == "Tearin Bot":
                    self.check_tearin()
                    continue
                if mode == "Nightbot":
                    connection = http.client.HTTPSConnection("api.nightbot.tv", timeout=5)
                    try:
                        connection.request("GET", "/1/song_requests/queue",
                            headers={"Authorization": "Bearer " + cfg["nightbot_token"]})
                        response = connection.getresponse()
                        if response.status != 200:
                            self.status = f"Nightbot · HTTP {response.status}"
                            self.stop.wait(10)
                            continue
                        result = json.load(response)
                    finally:
                        connection.close()
                elif mode == "Chat + SMTC" and (self.pending or self.active):
                    result = asyncio.run(self.read_player(cfg["request_player"]))
                else:
                    continue
                with self.lock:
                    if self.stop.is_set() or dict(cfg) != dict(load_settings()["REQUESTS"]):
                        continue
                    if mode == "Nightbot":
                        self.nightbot(result, cfg)
                    else:
                        self.follow_player(result, cfg)
                    self.status = f"{mode} · в очереди {len(self.pending)}"
                if mode == "Nightbot":
                    self.stop.wait(2)
            except Exception as exc:
                self.status = "Ошибка подключения · " + type(exc).__name__
                self.stop.wait(5)

    def event(self, data, cfg):
        with self.lock:
            action = data.get("event")
            if action == "clear":
                self.clear()
                return
            key = data.get("id")
            if not isinstance(key, str) or not key.strip() or len(key) > 128:
                raise ValueError("Expected a unique string id")
            if action == "end":
                self.pending.pop(key, None)
                if self.active and self.active["id"] == key:
                    self.active = None
                if not self.pending and not self.active:
                    self.live_title = self.stopped_at = None
                self.status = f"В очереди {len(self.pending)}"
                if not self.pending and not self.active:
                    self.restore_music()
                return
            if action not in ("enqueue", "start"):
                raise ValueError("Expected enqueue, start, end or clear")
            if self.active and self.active["id"] == key:
                return
            item = {**self.pending.get(key, {}), **data}
            for field in ("user", "title", "artist"):
                value = item.get(field, "")
                if not isinstance(value, str) or len(value) > 256:
                    raise ValueError("Invalid " + field)
                item[field] = value.strip()
            if not item["user"] or not item["title"]:
                raise ValueError("Expected user and title")
            seconds = item.get("duration", 0)
            if not isinstance(seconds, (float, int)) or not 0 <= seconds <= 86400:
                raise ValueError("Invalid duration in seconds")
            if action == "enqueue" and len(self.pending) >= 500:
                raise ValueError("Queue full")
            self.resume_until = None
            if self.paused is None and (action == "start" or cfg.getboolean("pause_on_enqueue")):
                asyncio.run(self.pause(cfg["player"]))
            if action == "enqueue":
                self.pending[key] = item
                self.status = f"В очереди {len(self.pending)}"
                return
            self.pending.pop(key, None)
            self.status = f"В очереди {len(self.pending)}"
            self.request_player = cfg["request_player"] or None
            self.active = dict(id=key, user=item["user"], title=item["title"],
                               artist=item["artist"], duration=int(seconds * 1000),
                               player=cfg["request_player"], cover=self.cover_url(item.get("cover")),
                               started=datetime.datetime.now(datetime.timezone.utc).isoformat())

    def overlay(self, payload):
        with self.lock:
            item = self.active
            if not item:
                if self.request_player:
                    old = [s for s in payload["sessions"] if s["source_app_id"] == self.request_player]
                    if old and all(s["playback_info"]["PlaybackStatus"] != 4 for s in old):
                        payload = {**payload, "sessions": [s for s in payload["sessions"]
                                                           if s["source_app_id"] != self.request_player]}
                    else:
                        self.request_player = None
                if self.empty_since is not None or self.paused is not None or self.pending:
                    return {**payload, "request_idle": True}
                return payload
            live = next((s for s in payload["sessions"]
                         if s["source_app_id"] == item["player"] and
                         s["playback_info"]["PlaybackStatus"] == 4), None)
            session = live or {
                "source_app_id": "bot",
                "media_properties": {"Title": item["title"], "Artist": item["artist"]},
                "playback_info": {"PlaybackStatus": 4 if item.get("playing", True) else 5},
                "timeline_properties": item.get("timeline") or {"Position": 0, "EndTime": item["duration"],
                                        "LastUpdatedTime": item["started"]},
            }
            media = session["media_properties"].copy()
            artist = media.get("Artist") or item["artist"]
            cover = media.get("Thumbnail") or item.get("cover")
            if "streamer" in item and (not artist or not cover):
                matches = [s["media_properties"] for s in payload["sessions"]
                           if s["source_app_id"] != item["streamer"]
                           and s["playback_info"]["PlaybackStatus"] == 4
                           and (s["media_properties"].get("Title") or "").strip().casefold() == item["title"].casefold()
                           and (not artist or (s["media_properties"].get("Artist") or "").casefold() == artist.casefold())]
                if len(matches) == 1:
                    artist = artist or matches[0].get("Artist")
                    cover = cover or matches[0].get("Thumbnail")
            media.update(Artist=artist or "", Thumbnail=cover)
            session = {**session, "media_properties": media}
            paused_player = False
            if "streamer" in item and "playing" not in item and not live:
                # Embedded players can publish their state only through Windows.
                candidates = [s for s in payload["sessions"] if s["source_app_id"] != item["streamer"]
                              and (s["source_app_id"] == item["player"] if item["player"] else
                                   (s["media_properties"].get("Title") or "").strip().casefold() == item["title"].casefold())]
                paused_player = len(candidates) == 1 and candidates[0]["playback_info"]["PlaybackStatus"] in (3, 5)
            if item.get("playing") is False or paused_player:
                session = {**session, "playback_info": {**session["playback_info"], "PlaybackStatus": 5}}
            return {**payload, "song_request": {**session, "requester": item["user"],
                                                "request_id": item["id"]}}

    def register(self, app, load_settings):
        @app.post("/tearin")
        def tearin_snapshot():
            origin = request.headers.get("Origin", "")
            if request.remote_addr not in ("127.0.0.1", "::1") or (origin and not origin.startswith("chrome-extension://")):
                return "", 403
            if not request.content_length or request.content_length > 8192:
                return "", 413
            data = request.get_json(silent=True)
            if not isinstance(data, dict):
                return "", 400
            with self.lock:
                cfg = load_settings()["REQUESTS"]
                if cfg["mode"] != "Tearin Bot" or not cfg.getboolean("enabled") or not cfg["token"] or not hmac.compare_digest(
                        request.headers.get("Authorization", "").encode(), ("Bearer " + cfg["token"]).encode()):
                    return "", 403
                try:
                    if data.get("check") is True:
                        return jsonify(ok=True, bridge="tearin")
                    if data.get("disconnect") is True:
                        self.clear()
                    else:
                        self.tearin(data, cfg)
                except ValueError as exc:
                    return jsonify(error=str(exc)), 400
                except Exception:
                    return jsonify(error="Проверьте плеер Windows"), 503
            return jsonify(ok=True)

        @app.post("/requests")
        def bot_event():
            if request.remote_addr not in ("127.0.0.1", "::1") or request.headers.get("Origin"):
                return "", 403
            cfg = load_settings()["REQUESTS"]
            token = cfg["token"]
            if cfg["mode"] in ("Nightbot", "Tearin Bot") or not cfg.getboolean("enabled") or not token or not hmac.compare_digest(
                    request.headers.get("Authorization", "").encode(), ("Bearer " + token).encode()):
                return "", 403
            if not request.content_length or request.content_length > 8192:
                return "", 413
            data = request.get_json(silent=True) if request.is_json else request.form.to_dict()
            if not isinstance(data, dict):
                return "", 400
            try:
                self.event(data, cfg)
            except ValueError as error:
                return jsonify(error=str(error)), 400
            except Exception:
                return jsonify(error="Windows media session unavailable"), 503
            return jsonify(ok=True)
