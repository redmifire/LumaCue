"""Read the Windows media library on demand for the local OBS clients."""
import asyncio
from collections import OrderedDict
from hashlib import sha256
import threading
from time import monotonic

from winrt.windows.media.control import GlobalSystemMediaTransportControlsSessionManager
from winrt.windows.storage.streams import DataReader


class MediaCatalog:
    def __init__(self):
        self.lock = threading.Lock()
        self.pictures = OrderedDict()
        self.tracks = OrderedDict()
        self.refresh_at = 0
        self.snapshot = {"sessions": []}

    async def artwork(self, key, reference):
        stamp = monotonic()
        expires, address = self.tracks.get(key, (0, None))
        if expires > stamp and address in self.pictures:
            self.pictures.move_to_end(address)
            return address
        stream = await reference.open_read_async()
        length = stream.size
        if not 0 < length <= 10_000_000:
            return None
        reader = DataReader(stream.get_input_stream_at(0))
        if await reader.load_async(length) != length:
            return None
        pixels = bytearray(length)
        reader.read_bytes(pixels)
        address = "/covers/" + sha256(pixels).hexdigest()
        self.pictures[address] = bytes(pixels)
        self.tracks[key] = (stamp + 8, address)
        for cache, entry in [(self.tracks, key), (self.pictures, address)]:
            cache.move_to_end(entry)
            if len(cache) > 40:
                cache.popitem(last=False)
        return address

    async def describe(self, session):
        info = await session.try_get_media_properties_async()
        source = session.source_app_user_model_id
        text = {}
        for name in ("title", "artist", "album_title", "album_artist", "subtitle", "track_number", "album_track_count"):
            text[name.title().replace("_", "")] = getattr(info, name, "") or (0 if name.endswith(("number", "count")) else "")
        text["Genres"] = list(info.genres) if info and info.genres else []
        text["Thumbnail"] = None
        if info and info.thumbnail:
            try:
                key = (source, text["Title"], text["Artist"], text["AlbumTitle"], text["TrackNumber"])
                text["Thumbnail"] = await self.artwork(key, info.thumbnail)
            except (OSError, RuntimeError, ValueError):
                pass
        clock = session.get_timeline_properties()
        bounds = {}
        for name in ("start_time", "end_time", "position", "min_seek_time", "max_seek_time"):
            value = getattr(clock, name, None)
            bounds[name.title().replace("_", "")] = int(value.total_seconds() * 1000) if value else 0
        stamp = getattr(clock, "last_updated_time", None)
        bounds["LastUpdatedTime"] = stamp.isoformat() if stamp else None
        transport = session.get_playback_info()
        playback = {
            "PlaybackStatus": getattr(transport.playback_status, "value", 0),
            "PlaybackRate": transport.playback_rate or 1,
            "PlaybackType": getattr(transport.playback_type, "value", 0),
            "AutoRepeatMode": getattr(transport.auto_repeat_mode, "value", 0),
            "IsShuffleActive": bool(transport.is_shuffle_active),
        }
        return dict(source_app_id=source, media_properties=text, playback_info=playback, timeline_properties=bounds)

    async def collect(self):
        manager = await GlobalSystemMediaTransportControlsSessionManager.request_async()
        current = manager.get_current_session()
        records = []
        for session in manager.get_sessions():
            try:
                records.append(await self.describe(session))
            except (RuntimeError, OSError, AttributeError):
                continue  # A browser tab can close during enumeration.
        return dict(current_session_id=getattr(current, "source_app_user_model_id", None), sessions=records)

    def read(self):
        with self.lock:
            if monotonic() >= self.refresh_at:
                try:
                    self.snapshot = asyncio.run(self.collect())
                except (RuntimeError, OSError):
                    self.snapshot = {"sessions": [], "current_session_id": None}
                self.refresh_at = monotonic() + 0.45
            return self.snapshot
