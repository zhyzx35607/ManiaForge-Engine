"""保存曲库收藏、歌单顺序和自动续玩偏好。"""

from __future__ import annotations

import json
import os
import tempfile
import threading
import uuid
from contextlib import contextmanager
from pathlib import Path
from typing import Any, Iterator


def _default_path() -> Path:
    override = os.environ.get("MANIAFORGE_PLAYLISTS_FILE")
    if override:
        return Path(override).expanduser()
    data_home = Path(os.environ.get("XDG_DATA_HOME", Path.home() / ".local" / "share"))
    return data_home / "maniaforge" / "playlists.json"


class PlaylistStore:
    """以单个小型 JSON 文件保存本机收藏和练习歌单。"""

    def __init__(self, path: str | Path | None = None) -> None:
        self.path = Path(path).expanduser() if path is not None else _default_path()
        self._lock = threading.RLock()

    @contextmanager
    def _transaction(self) -> Iterator[None]:
        """Serialize state changes across both threads and processes."""
        with self._lock:
            self.path.parent.mkdir(parents=True, exist_ok=True)
            lock_path = self.path.with_name(self.path.name + ".lock")
            with lock_path.open("a+b") as lock_file:
                if os.name == "nt":
                    import msvcrt

                    lock_file.seek(0, os.SEEK_END)
                    if lock_file.tell() == 0:
                        lock_file.write(b"\0")
                        lock_file.flush()
                    lock_file.seek(0)
                    msvcrt.locking(lock_file.fileno(), msvcrt.LK_LOCK, 1)
                    try:
                        yield
                    finally:
                        lock_file.seek(0)
                        msvcrt.locking(lock_file.fileno(), msvcrt.LK_UNLCK, 1)
                else:
                    import fcntl

                    fcntl.flock(lock_file.fileno(), fcntl.LOCK_EX)
                    try:
                        yield
                    finally:
                        fcntl.flock(lock_file.fileno(), fcntl.LOCK_UN)

    def _read(self) -> dict[str, Any]:
        if not self.path.is_file():
            return {"version": 1, "favorites": [], "playlists": [], "auto_advance": False}
        try:
            value = json.loads(self.path.read_text(encoding="utf-8"))
        except (OSError, json.JSONDecodeError) as error:
            raise ValueError(f"无法读取歌单文件 {self.path}：{error}") from error
        if (
            not isinstance(value, dict)
            or value.get("version") != 1
            or not isinstance(value.get("favorites"), list)
            or not isinstance(value.get("playlists"), list)
            or not isinstance(value.get("auto_advance"), bool)
        ):
            raise ValueError(f"歌单文件格式无效：{self.path}")
        if any(not isinstance(song_id, str) for song_id in value["favorites"]):
            raise ValueError(f"歌单文件中的收藏格式无效：{self.path}")
        for playlist in value["playlists"]:
            if (
                not isinstance(playlist, dict)
                or not isinstance(playlist.get("id"), str)
                or not isinstance(playlist.get("name"), str)
                or not isinstance(playlist.get("items"), list)
                or any(not self._valid_item(item) for item in playlist["items"])
            ):
                raise ValueError(f"歌单文件中的歌单格式无效：{self.path}")
        return value

    @staticmethod
    def _valid_item(item: Any) -> bool:
        return (
            isinstance(item, dict)
            and isinstance(item.get("song_id"), str)
            and bool(item["song_id"].strip())
            and isinstance(item.get("chart_path"), str)
            and bool(item["chart_path"].strip())
            and isinstance(item.get("difficulty"), str)
            and bool(item["difficulty"].strip())
            and (item.get("audio_path") is None or isinstance(item.get("audio_path"), str))
            and (
                item.get("chart_index") is None
                or (
                    isinstance(item.get("chart_index"), int)
                    and not isinstance(item.get("chart_index"), bool)
                    and item["chart_index"] >= 1
                )
            )
        )

    def _write(self, value: dict[str, Any]) -> None:
        self.path.parent.mkdir(parents=True, exist_ok=True)
        temporary: Path | None = None
        try:
            with tempfile.NamedTemporaryFile(
                mode="w",
                encoding="utf-8",
                prefix=f".{self.path.name}.",
                suffix=".tmp",
                dir=self.path.parent,
                delete=False,
            ) as output:
                temporary = Path(output.name)
                output.write(json.dumps(value, ensure_ascii=False, indent=2) + "\n")
            temporary.replace(self.path)
        finally:
            if temporary is not None:
                temporary.unlink(missing_ok=True)

    def snapshot(self) -> dict[str, Any]:
        """返回收藏、歌单与自动续玩设置的副本。"""
        with self._lock:
            value = self._read()
            return {
                "favorites": list(value["favorites"]),
                "playlists": [
                    {**playlist, "items": [dict(item) for item in playlist["items"]]}
                    for playlist in value["playlists"]
                ],
                "auto_advance": value["auto_advance"],
            }

    def is_favorite(self, song_id: str) -> bool:
        with self._lock:
            return song_id in self._read()["favorites"]

    def set_favorite(self, song_id: str, favorite: bool) -> bool:
        if not isinstance(song_id, str) or not song_id.strip():
            raise ValueError("歌曲编号不能为空")
        if not isinstance(favorite, bool):
            raise ValueError("收藏状态必须是布尔值")
        with self._transaction():
            value = self._read()
            favorites = value["favorites"]
            if favorite and song_id not in favorites:
                favorites.append(song_id)
            elif not favorite and song_id in favorites:
                favorites.remove(song_id)
            else:
                return favorite
            self._write(value)
            return favorite

    def toggle_favorite(self, song_id: str) -> bool:
        """切换收藏状态并返回切换后的状态。"""
        if not isinstance(song_id, str) or not song_id.strip():
            raise ValueError("歌曲编号不能为空")
        with self._transaction():
            value = self._read()
            favorites = value["favorites"]
            if song_id in favorites:
                favorites.remove(song_id)
                favorite = False
            else:
                favorites.append(song_id)
                favorite = True
            self._write(value)
            return favorite

    def create_playlist(self, name: str) -> dict[str, Any]:
        name = self._name(name)
        playlist = {"id": uuid.uuid4().hex, "name": name, "items": []}
        with self._transaction():
            value = self._read()
            value["playlists"].append(playlist)
            self._write(value)
        return {**playlist, "items": []}

    def rename_playlist(self, playlist_id: str, name: str) -> dict[str, Any]:
        name = self._name(name)
        with self._transaction():
            value = self._read()
            playlist = self._find(value, playlist_id)
            playlist["name"] = name
            self._write(value)
            return {**playlist, "items": [dict(item) for item in playlist["items"]]}

    def add_item(self, playlist_id: str, item: dict[str, Any]) -> dict[str, Any]:
        """按当前曲库记录加入具体谱面；歌曲编号、谱面路径和难度均持久保存。"""
        if not isinstance(item, dict) or not self._valid_item(item):
            raise ValueError("歌单项目必须包含歌曲编号、谱面路径和难度")
        if item.get("audio_path") is not None and not item["audio_path"].strip():
            raise ValueError("音频路径必须是非空路径或空值")
        stored = {
            "song_id": item["song_id"],
            "chart_path": str(Path(item["chart_path"]).expanduser()),
            "audio_path": (
                str(Path(item["audio_path"]).expanduser())
                if item.get("audio_path")
                else None
            ),
            "title": str(item.get("title") or ""),
            "artist": str(item.get("artist") or ""),
            "difficulty": item["difficulty"],
            "chart_index": item.get("chart_index"),
            "format": str(item.get("format") or ""),
        }
        if not stored["song_id"] or not stored["chart_path"] or not stored["difficulty"]:
            raise ValueError("歌曲编号、谱面路径和难度不能为空")
        with self._transaction():
            value = self._read()
            playlist = self._find(value, playlist_id)
            if not any(
                (existing["chart_path"], existing.get("chart_index"))
                == (stored["chart_path"], stored["chart_index"])
                for existing in playlist["items"]
            ):
                playlist["items"].append(stored)
                self._write(value)
            return {**playlist, "items": [dict(row) for row in playlist["items"]]}

    def remove_item(self, playlist_id: str, chart_path: str, chart_index: int | None = None) -> dict[str, Any]:
        if chart_index is not None and (
            not isinstance(chart_index, int) or isinstance(chart_index, bool) or chart_index < 1
        ):
            raise ValueError("谱面序号必须是正整数或空值")
        path = str(Path(chart_path).expanduser())
        with self._transaction():
            value = self._read()
            playlist = self._find(value, playlist_id)
            remaining = [
                item
                for item in playlist["items"]
                if not (item["chart_path"] == path and item.get("chart_index") == chart_index)
            ]
            if len(remaining) != len(playlist["items"]):
                playlist["items"] = remaining
                self._write(value)
            return {**playlist, "items": [dict(row) for row in playlist["items"]]}

    def move_item(self, playlist_id: str, from_index: int, to_index: int) -> dict[str, Any]:
        with self._transaction():
            value = self._read()
            playlist = self._find(value, playlist_id)
            items = playlist["items"]
            if not 0 <= from_index < len(items) or not 0 <= to_index < len(items):
                raise IndexError("歌单排序位置超出范围")
            item = items.pop(from_index)
            items.insert(to_index, item)
            self._write(value)
            return {**playlist, "items": [dict(row) for row in items]}

    def set_auto_advance(self, enabled: bool) -> bool:
        if not isinstance(enabled, bool):
            raise ValueError("自动续玩选项必须是布尔值")
        with self._transaction():
            value = self._read()
            if value["auto_advance"] != enabled:
                value["auto_advance"] = enabled
                self._write(value)
        return enabled

    def missing_items(self, playlist_id: str) -> list[dict[str, Any]]:
        """列出谱面或配套音频已不可用的项目，供启动前提示玩家处理。"""
        with self._lock:
            playlist = self._find(self._read(), playlist_id)
            missing = []
            for item in playlist["items"]:
                resources = []
                if not Path(item["chart_path"]).is_file():
                    resources.append("谱面")
                audio_path = item.get("audio_path")
                if not audio_path or not Path(audio_path).is_file():
                    resources.append("音频")
                if resources:
                    missing.append({**item, "missing_resources": resources})
            return missing

    @staticmethod
    def _name(name: str) -> str:
        if not isinstance(name, str) or not name.strip():
            raise ValueError("歌单名称不能为空")
        return name.strip()

    @staticmethod
    def _find(value: dict[str, Any], playlist_id: str) -> dict[str, Any]:
        for playlist in value["playlists"]:
            if playlist["id"] == playlist_id:
                return playlist
        raise KeyError(f"找不到歌单：{playlist_id}")
