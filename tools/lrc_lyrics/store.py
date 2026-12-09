"""Persist imported LRC text and per-song display offsets on this machine."""

from __future__ import annotations

import json
import os
import threading
from pathlib import Path
from typing import Any

from .parser import parse_lrc


def _default_path() -> Path:
    override = os.environ.get("MANIAFORGE_LYRICS_FILE")
    if override:
        return Path(override).expanduser()
    data_home = Path(os.environ.get("XDG_DATA_HOME", Path.home() / ".local" / "share"))
    return data_home / "maniaforge" / "lyrics.json"


class LyricsStore:
    """A small JSON store indexed by the song library's stable ``song_id``."""

    def __init__(self, path: str | Path | None = None) -> None:
        self.path = Path(path).expanduser() if path is not None else _default_path()
        self._lock = threading.RLock()

    def _songs(self) -> dict[str, dict[str, Any]]:
        if not self.path.is_file():
            return {}
        try:
            value = json.loads(self.path.read_text(encoding="utf-8"))
        except (OSError, json.JSONDecodeError) as error:
            raise ValueError(f"无法读取歌词设置 {self.path}：{error}") from error
        songs = value.get("songs") if isinstance(value, dict) and value.get("version") == 1 else None
        if not isinstance(songs, dict):
            raise ValueError(f"歌词设置格式无效：{self.path}")
        for record in songs.values():
            if (
                not isinstance(record, dict)
                or not isinstance(record.get("lrc_text"), str)
                or not isinstance(record.get("offset_ms"), int)
                or isinstance(record.get("offset_ms"), bool)
            ):
                raise ValueError(f"歌词设置格式无效：{self.path}")
        return songs

    def _save_songs(self, songs: dict[str, dict[str, Any]]) -> None:
        self.path.parent.mkdir(parents=True, exist_ok=True)
        temporary = self.path.with_name(self.path.name + ".tmp")
        try:
            temporary.write_text(
                json.dumps({"version": 1, "songs": songs}, ensure_ascii=False, indent=2) + "\n",
                encoding="utf-8",
            )
            temporary.replace(self.path)
        finally:
            temporary.unlink(missing_ok=True)

    @staticmethod
    def _check_song_id(song_id: str) -> None:
        if not isinstance(song_id, str) or not song_id.strip():
            raise ValueError("歌曲标识不能为空")

    def get(self, song_id: str) -> dict[str, Any] | None:
        """Return the stored ``lrc_text`` and ``offset_ms`` for a song."""
        self._check_song_id(song_id)
        with self._lock:
            record = self._songs().get(song_id)
            return dict(record) if record is not None else None

    def save(self, song_id: str, lrc_text: str, offset_ms: int | None = None) -> dict[str, Any]:
        """Add or replace a song's LRC while preserving its offset if omitted."""
        self._check_song_id(song_id)
        if not isinstance(lrc_text, str) or not parse_lrc(lrc_text):
            raise ValueError("内容中没有有效的 LRC 时间标签和歌词")
        if offset_ms is not None and (not isinstance(offset_ms, int) or isinstance(offset_ms, bool)):
            raise ValueError("歌词偏移必须是整数毫秒")
        with self._lock:
            songs = self._songs()
            previous = songs.get(song_id, {})
            record = {
                "lrc_text": lrc_text,
                "offset_ms": offset_ms if offset_ms is not None else previous.get("offset_ms", 0),
            }
            songs[song_id] = record
            self._save_songs(songs)
            return dict(record)

    def set_offset(self, song_id: str, offset_ms: int) -> dict[str, Any]:
        """Update the display offset without changing the imported LRC."""
        self._check_song_id(song_id)
        if not isinstance(offset_ms, int) or isinstance(offset_ms, bool):
            raise ValueError("歌词偏移必须是整数毫秒")
        with self._lock:
            songs = self._songs()
            if song_id not in songs:
                raise KeyError(song_id)
            songs[song_id]["offset_ms"] = offset_ms
            self._save_songs(songs)
            return dict(songs[song_id])

    def remove(self, song_id: str) -> bool:
        """Remove imported lyrics and their offset, returning whether one existed."""
        self._check_song_id(song_id)
        with self._lock:
            songs = self._songs()
            if song_id not in songs:
                return False
            del songs[song_id]
            self._save_songs(songs)
            return True
