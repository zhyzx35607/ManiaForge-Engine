#!/usr/bin/env python3
"""Serve the local Mania song library browser."""

from __future__ import annotations

import argparse
import json
import mimetypes
import re
import secrets
import subprocess
import sys
import tempfile
import threading
import time
from functools import partial
from http.server import SimpleHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path
from urllib.parse import parse_qs, unquote, urlsplit


TOOL_DIR = Path(__file__).resolve().parent
REPO_ROOT = TOOL_DIR.parents[1]
sys.path.insert(0, str(REPO_ROOT))

from tools.song_library.store import LibraryStore  # noqa: E402
from tools.lrc_lyrics.store import LyricsStore  # noqa: E402
from tools.lrc_lyrics.parser import parse_lrc  # noqa: E402
from tools.playlists.store import PlaylistStore  # noqa: E402
from tools.score_history.store import query_records, read_records  # noqa: E402


MAX_REQUEST_BYTES = 128 * 1024
MAX_CHART_BYTES = 16 * 1024 * 1024
MAX_MIDI_BYTES = 16 * 1024 * 1024
MIDI_UPLOAD_TTL_SECONDS = 20 * 60
MIDI_UPLOAD_LIMIT = 8
SM_NOTES = re.compile(r"#NOTES\s*:\s*.*?;", re.IGNORECASE | re.DOTALL)
_MIDI_UPLOADS: dict[str, tuple[float, str, bytes]] = {}
_MIDI_UPLOADS_LOCK = threading.RLock()


class SongLibraryHandler(SimpleHTTPRequestHandler):
    def __init__(self, *args, library_store: LibraryStore, lyrics_store: LyricsStore | None = None, playlist_store: PlaylistStore | None = None, player_url: str, score_history_path: Path | None = None, **kwargs):
        self.library_store = library_store
        self.lyrics_store = lyrics_store or LyricsStore()
        self.playlist_store = playlist_store or PlaylistStore()
        self.score_history_path = score_history_path
        self.player_url = player_url.rstrip("/") + "/"
        super().__init__(*args, **kwargs)

    def translate_path(self, path: str) -> str:
        if urlsplit(path).path == "/song_preview/preview.js":
            return str(REPO_ROOT / "tools" / "song_preview" / "preview.js")
        return super().translate_path(path)

    def end_headers(self) -> None:
        origin = self.headers.get("Origin", "")
        parts = urlsplit(origin)
        if parts.scheme in {"http", "https"} and parts.hostname in {"127.0.0.1", "localhost", "::1"}:
            self.send_header("Access-Control-Allow-Origin", origin)
            self.send_header("Vary", "Origin")
        super().end_headers()

    def do_OPTIONS(self) -> None:
        origin = self.headers.get("Origin", "")
        parts = urlsplit(origin)
        if parts.scheme not in {"http", "https"} or parts.hostname not in {"127.0.0.1", "localhost", "::1"}:
            self.send_error(403)
            return
        self.send_response(204)
        self.send_header("Access-Control-Allow-Methods", "GET, POST, PATCH, DELETE, OPTIONS")
        self.send_header("Access-Control-Allow-Headers", "Content-Type, Range")
        self.send_header("Access-Control-Max-Age", "600")
        self.send_header("Content-Length", "0")
        self.end_headers()

    def _json(self, status: int, value: dict) -> None:
        encoded = json.dumps(value, ensure_ascii=False).encode("utf-8")
        self.send_response(status)
        self.send_header("Content-Type", "application/json; charset=utf-8")
        self.send_header("Content-Length", str(len(encoded)))
        self.send_header("Cache-Control", "no-store")
        self.end_headers()
        self.wfile.write(encoded)

    def _html(self, status: int, value: str) -> None:
        encoded = value.encode("utf-8")
        self.send_response(status)
        self.send_header("Content-Type", "text/html; charset=utf-8")
        self.send_header("Content-Length", str(len(encoded)))
        self.send_header("Cache-Control", "no-store")
        self.end_headers()
        self.wfile.write(encoded)

    def _bytes(self, status: int, content_type: str, value: bytes) -> None:
        self.send_response(status)
        self.send_header("Content-Type", content_type)
        self.send_header("Content-Length", str(len(value)))
        self.send_header("Cache-Control", "no-store")
        self.end_headers()
        self.wfile.write(value)

    @staticmethod
    def _remember_midi(filename: str, data: bytes) -> str:
        now = time.monotonic()
        with _MIDI_UPLOADS_LOCK:
            for upload_id, (created, _, _) in list(_MIDI_UPLOADS.items()):
                if now - created > MIDI_UPLOAD_TTL_SECONDS:
                    del _MIDI_UPLOADS[upload_id]
            if len(_MIDI_UPLOADS) >= MIDI_UPLOAD_LIMIT:
                oldest = min(_MIDI_UPLOADS, key=lambda key: _MIDI_UPLOADS[key][0])
                del _MIDI_UPLOADS[oldest]
            upload_id = secrets.token_urlsafe(18)
            _MIDI_UPLOADS[upload_id] = (now, filename, data)
        return upload_id

    @staticmethod
    def _uploaded_midi(upload_id: object) -> tuple[str, bytes]:
        if not isinstance(upload_id, str) or not upload_id:
            raise ValueError("请先选择 MIDI 文件")
        with _MIDI_UPLOADS_LOCK:
            item = _MIDI_UPLOADS.get(upload_id)
            if item is None:
                raise ValueError("MIDI 上传已过期，请重新选择文件")
            created, filename, data = item
            if time.monotonic() - created > MIDI_UPLOAD_TTL_SECONDS:
                del _MIDI_UPLOADS[upload_id]
                raise ValueError("MIDI 上传已过期，请重新选择文件")
            return filename, data

    @staticmethod
    def _read_uploaded_document(filename: str, data: bytes):
        from tools.midi_chart_maker.generator import read_midi

        safe_name = Path(filename).name or "旋律.mid"
        with tempfile.TemporaryDirectory(prefix="maniaforge-midi-", dir=REPO_ROOT) as temporary:
            source = Path(temporary) / safe_name
            source.write_bytes(data)
            return read_midi(source)

    @staticmethod
    def _midi_json_request(body: dict) -> tuple[str, bytes, int]:
        filename, data = SongLibraryHandler._uploaded_midi(body.get("upload_id"))
        track_index = body.get("track_index")
        if not isinstance(track_index, int) or isinstance(track_index, bool) or track_index < 0:
            raise ValueError("旋律轨道编号无效")
        return filename, data, track_index

    def _body(self) -> dict:
        length = int(self.headers.get("Content-Length", "0"))
        if length < 1 or length > MAX_REQUEST_BYTES:
            raise ValueError("请求正文必须为 1 字节至 128 KB")
        body = json.loads(self.rfile.read(length))
        if not isinstance(body, dict):
            raise ValueError("request body must be a JSON object")
        return body

    def _source_file(self, raw_path: str) -> Path | None:
        source = Path(raw_path).expanduser().resolve(strict=True)
        if not source.is_file():
            return None
        snapshot = self.library_store.snapshot()
        for root in snapshot["roots"]:
            configured = Path(root["path"]).expanduser().resolve()
            try:
                source.relative_to(configured)
            except ValueError:
                continue
            return source
        return None

    def _query_source(self) -> tuple[Path | None, int | None]:
        query = parse_qs(urlsplit(self.path).query, keep_blank_values=True)
        values = query.get("path", [])
        if len(values) != 1 or not values[0]:
            return None, None
        chart_indexes = query.get("chart_index", [])
        if len(chart_indexes) > 1:
            return None, None
        try:
            chart_index = int(chart_indexes[0]) if chart_indexes else None
            if chart_index is not None and chart_index < 1:
                return None, None
            return self._source_file(values[0]), chart_index
        except (OSError, RuntimeError, ValueError):
            return None, None

    def _convert_sm_chart(self, source: Path, chart_index: int | None) -> bytes:
        if chart_index is None:
            raise ValueError("selected StepMania chart is missing its difficulty index")
        text = source.read_text(encoding="utf-8-sig")
        matches = list(SM_NOTES.finditer(text))
        if chart_index > len(matches):
            raise ValueError("selected StepMania difficulty was not found; rescan this folder")
        selected = matches[chart_index - 1]
        selected_text = text[:matches[0].start()] + selected.group(0) + text[matches[-1].end():]
        with tempfile.TemporaryDirectory(prefix="maniaforge-song-library-", dir=REPO_ROOT) as temporary:
            selected_source = Path(temporary) / source.name
            selected_source.write_text(selected_text, encoding="utf-8")
            return self._run_converter(selected_source)

    @staticmethod
    def _run_converter(source: Path) -> bytes:
        converted = subprocess.run(
            [
                "cargo", "run", "--quiet", "-p", "mania-chart-converter", "--",
                "convert", str(source), "--to", "osu",
            ],
            cwd=REPO_ROOT,
            capture_output=True,
            text=True,
            # The first invocation can compile the converter in a cold checkout.
            timeout=600,
            check=False,
        )
        if converted.returncode:
            lines = [line.strip() for line in converted.stderr.splitlines() if line.strip()]
            detail = next((line.partition(":")[2].strip() for line in lines if line.startswith("mania-chart-converter:")), "chart conversion failed")
            raise RuntimeError(detail)
        return converted.stdout.encode("utf-8")

    def do_GET(self) -> None:
        request = urlsplit(self.path)
        if request.path == "/midi-maker":
            self.send_response(301)
            self.send_header("Location", "/midi-maker/")
            self.send_header("Content-Length", "0")
            self.end_headers()
            return
        if request.path == "/midi-maker/":
            try:
                from tools.midi_chart_maker.ui import render_page

                self._html(200, render_page())
            except (ImportError, OSError) as error:
                self._json(500, {"error": f"MIDI 制谱界面无法载入：{error}"})
            return
        if request.path == "/api/lyrics":
            try:
                self._json(200, self._lyrics_payload(self.lyrics_store.get(self._query_song_id())))
            except (OSError, ValueError) as error:
                self._json(400, {"error": str(error)})
            return
        if request.path == "/api/config":
            self._json(200, {"player_url": self.player_url})
            return
        if request.path == "/api/library":
            try:
                snapshot = self.library_store.snapshot()
                try:
                    records = read_records(self.score_history_path)
                except (OSError, ValueError):
                    records = []
                records_by_chart: dict[tuple[str, str], list[dict]] = {}
                for record in records:
                    key = (record["song_id"], record["chart"]["difficulty"].casefold())
                    records_by_chart.setdefault(key, []).append(record)
                for row in snapshot["rows"]:
                    matching_records = records_by_chart.get(
                        (row["song_id"], row["difficulty"].casefold()),
                        [],
                    )
                    summary = query_records(
                        matching_records,
                        difficulty=row["difficulty"],
                    )
                    row["score_summary"] = {key: summary[key] for key in ("best", "recent")}
                self._json(200, snapshot)
            except (OSError, ValueError) as error:
                self._json(500, {"error": str(error)})
            return
        if request.path == "/api/playlists":
            try:
                self._json(200, self.playlist_store.snapshot())
            except (OSError, ValueError) as error:
                self._json(500, {"error": str(error)})
            return
        playlist_match = re.fullmatch(r"/api/playlists/([^/]+)", request.path)
        if playlist_match:
            playlist_id = unquote(playlist_match.group(1))
            try:
                playlist = next(
                    (row for row in self.playlist_store.snapshot()["playlists"] if row["id"] == playlist_id),
                    None,
                )
            except (OSError, ValueError) as error:
                self._json(500, {"error": str(error)})
                return
            if playlist is None:
                self._json(404, {"error": "找不到该歌单"})
            else:
                self._json(200, playlist)
            return

        if request.path in {"/api/audio", "/api/chart"}:
            source, chart_index = self._query_source()
            if source is None:
                self._json(404, {"error": "source file is missing or outside the imported folders"})
                return
            if request.path == "/api/chart":
                if source.suffix.lower() not in {".osu", ".sm", ".json"}:
                    self._json(415, {"error": "Ghost Race supports osu!mania, StepMania, and canonical JSON chart sources"})
                    return
                try:
                    if source.suffix.lower() == ".osu":
                        data = source.read_bytes()
                    elif source.suffix.lower() == ".sm":
                        data = self._convert_sm_chart(source, chart_index)
                    else:
                        data = self._run_converter(source)
                except (OSError, UnicodeError, ValueError) as error:
                    self._json(404, {"error": str(error)})
                    return
                except subprocess.TimeoutExpired:
                    self._json(504, {"error": "chart conversion timed out"})
                    return
                except RuntimeError as error:
                    self._json(422, {"error": str(error)})
                    return
                if len(data) > MAX_CHART_BYTES:
                    self._json(413, {"error": "chart is larger than the 16 MB player limit"})
                    return
                self.send_response(200)
                self.send_header("Content-Type", "text/plain; charset=utf-8")
                self.send_header("Content-Length", str(len(data)))
                self.send_header("Cache-Control", "no-store")
                self.end_headers()
                self.wfile.write(data)
                return

            try:
                size = source.stat().st_size
                content_type = mimetypes.guess_type(source.name)[0] or "application/octet-stream"
                start, end, status = 0, size - 1, 200
                requested_range = self.headers.get("Range")
                if requested_range:
                    try:
                        unit, bounds = requested_range.split("=", 1)
                        first, last = bounds.split("-", 1)
                        if unit != "bytes" or "," in bounds:
                            raise ValueError
                        if first:
                            start = int(first)
                            end = min(int(last), size - 1) if last else size - 1
                        else:
                            suffix = int(last)
                            if suffix <= 0:
                                raise ValueError
                            start, end = max(0, size - suffix), size - 1
                        if start < 0 or start >= size or end < start:
                            raise ValueError
                        status = 206
                    except (ValueError, TypeError):
                        self.send_response(416)
                        self.send_header("Content-Range", f"bytes */{size}")
                        self.send_header("Content-Length", "0")
                        self.end_headers()
                        return
                length = end - start + 1 if size else 0
                self.send_response(status)
                self.send_header("Content-Type", content_type)
                self.send_header("Content-Length", str(length))
                self.send_header("Accept-Ranges", "bytes")
                if status == 206:
                    self.send_header("Content-Range", f"bytes {start}-{end}/{size}")
                self.send_header("Cache-Control", "no-store")
                self.end_headers()
                with source.open("rb") as audio:
                    audio.seek(start)
                    remaining = length
                    while remaining and (chunk := audio.read(min(64 * 1024, remaining))):
                        self.wfile.write(chunk)
                        remaining -= len(chunk)
            except OSError as error:
                self._json(404, {"error": str(error)})
            return

        super().do_GET()

    def do_POST(self) -> None:
        request_path = urlsplit(self.path).path
        if request_path == "/api/midi-maker/analyze":
            from tools.midi_chart_maker.generator import MidiFormatError

            try:
                length = int(self.headers.get("Content-Length", "0"))
                if length < 1 or length > MAX_MIDI_BYTES:
                    raise ValueError("MIDI 文件大小必须在 1 字节至 16 MB 之间")
                data = self.rfile.read(length)
                if len(data) != length:
                    raise ValueError("MIDI 文件上传不完整")
                filename = unquote(self.headers.get("X-MIDI-Filename", "旋律.mid"))
                safe_name = Path(filename.replace("\\", "/")).name[:180]
                safe_name = re.sub(r"[\x00-\x1f]", "_", safe_name) or "旋律.mid"
                document = self._read_uploaded_document(safe_name, data)
                upload_id = self._remember_midi(safe_name, data)
                tracks = [
                    {
                        "index": track.index,
                        "name": track.name,
                        "note_count": len(track.notes),
                        "duration_ms": max((note.end_ms for note in track.notes), default=0),
                    }
                    for track in document.tracks
                ]
                self._json(200, {
                    "upload_id": upload_id,
                    "title": document.title,
                    "duration_ms": document.duration_ms,
                    "tracks": tracks,
                })
            except (OSError, ValueError, MidiFormatError) as error:
                self._json(400, {"error": str(error)})
            return
        if request_path in {"/api/midi-maker/preview", "/api/midi-maker/chart-preview"}:
            try:
                from tools.midi_chart_maker.generator import generate_chart, render_audio

                body = self._body()
                filename, data, track_index = self._midi_json_request(body)
                document = self._read_uploaded_document(filename, data)
                if request_path.endswith("/chart-preview"):
                    difficulty = body.get("difficulty", "easy")
                    hold_threshold_ms = body.get("hold_threshold_ms", 250)
                    if not isinstance(hold_threshold_ms, int) or isinstance(hold_threshold_ms, bool):
                        raise ValueError("长音阈值必须是整数毫秒")
                    chart = generate_chart(
                        document,
                        track_index,
                        difficulty=difficulty,
                        hold_threshold_ms=hold_threshold_ms,
                        title=body.get("title") or None,
                        artist=body.get("artist", ""),
                    )
                    self._json(200, {
                        **chart["preview"],
                        "hold_count": sum(note["is_hold"] for note in chart["hit_objects"]),
                        "notes": [
                            {key: note[key] for key in ("time_ms", "end_time_ms", "column", "is_hold")}
                            for note in chart["hit_objects"]
                        ],
                    })
                    return

                track = document.tracks[track_index] if track_index < len(document.tracks) else None
                if track is None or not track.notes:
                    raise ValueError("所选轨道没有可试听的音符")
                origin_ms = min(note.start_ms for note in track.notes)
                audio_notes = [
                    {
                        "time_ms": note.start_ms - origin_ms,
                        "end_time_ms": note.start_ms - origin_ms + max(150, note.end_ms - note.start_ms),
                        "pitch": note.pitch,
                        "velocity": note.velocity,
                    }
                    for note in track.notes
                ]
                with tempfile.TemporaryDirectory(prefix="maniaforge-midi-preview-", dir=REPO_ROOT) as temporary:
                    audio_path = Path(temporary) / "preview.wav"
                    render_audio({"audio_notes": audio_notes}, audio_path)
                    self._bytes(200, "audio/wav", audio_path.read_bytes())
            except (OSError, TypeError, ValueError) as error:
                self._json(400, {"error": str(error)})
            return
        if request_path == "/api/midi-maker/generate":
            try:
                from tools.midi_chart_maker.cli import generate_to_directory

                body = self._body()
                filename, data, track_index = self._midi_json_request(body)
                root_path = body.get("root_path")
                if not isinstance(root_path, str) or not root_path.strip():
                    raise ValueError("请选择一个已登记的曲库目录")
                requested_root = Path(root_path).expanduser().resolve(strict=True)
                roots = {
                    str(Path(root["path"]).expanduser().resolve())
                    for root in self.library_store.snapshot()["roots"]
                    if root.get("exists")
                }
                if str(requested_root) not in roots or not requested_root.is_dir():
                    raise ValueError("输出目录必须是当前已登记且存在的曲库目录")
                difficulty = body.get("difficulty", "easy")
                hold_threshold_ms = body.get("hold_threshold_ms", 250)
                if not isinstance(hold_threshold_ms, int) or isinstance(hold_threshold_ms, bool):
                    raise ValueError("长音阈值必须是整数毫秒")
                output_dir = requested_root / "MIDI制谱" / str(body["upload_id"])[:8]
                with tempfile.TemporaryDirectory(prefix="maniaforge-midi-generate-", dir=REPO_ROOT) as temporary:
                    source = Path(temporary) / filename
                    source.write_bytes(data)
                    result = generate_to_directory(
                        source,
                        track_index + 1,
                        difficulty,
                        hold_threshold_ms,
                        output_dir,
                        title=body.get("title", ""),
                        artist=body.get("artist", ""),
                    )
                snapshot = self.library_store.rescan()
                chart_path = str(Path(result["chart_path"]).resolve())
                row = next((item for item in snapshot["rows"] if str(Path(item["chart_path"]).resolve()) == chart_path), None)
                if row is None:
                    raise RuntimeError("已生成谱面，但曲库重扫未能识别；请检查曲库目录权限")
                self._json(200, {**result, "row": row, "rows": snapshot["rows"], "roots": snapshot["roots"]})
            except (KeyError, OSError, RuntimeError, TypeError, ValueError) as error:
                self._json(400, {"error": str(error)})
            return
        if request_path == "/api/favorites":
            try:
                body = self._body()
                song_id = body.get("song_id")
                if not isinstance(song_id, str):
                    raise ValueError("必须提供歌曲编号")
                favorite = self.playlist_store.set_favorite(song_id, body.get("favorite"))
            except (OSError, TypeError, ValueError) as error:
                self._json(400, {"error": str(error)})
                return
            self._json(200, {"song_id": song_id, "favorite": favorite})
            return
        if request_path == "/api/playlists":
            try:
                playlist = self.playlist_store.create_playlist(self._body().get("name"))
            except (OSError, TypeError, ValueError) as error:
                self._json(400, {"error": str(error)})
                return
            self._json(201, playlist)
            return
        item_match = re.fullmatch(r"/api/playlists/([^/]+)/items", request_path)
        if item_match:
            try:
                body = self._body()
                chart_path = body.get("chart_path")
                if not isinstance(chart_path, str) or not chart_path.strip():
                    raise ValueError("必须提供谱面路径")
                requested_path = Path(chart_path).expanduser().resolve()
                chart_index = body.get("chart_index")
                if chart_index is not None and (not isinstance(chart_index, int) or isinstance(chart_index, bool) or chart_index < 1):
                    raise ValueError("谱面难度编号无效")
                row = next(
                    (
                        candidate
                        for candidate in self.library_store.snapshot()["rows"]
                        if Path(candidate["chart_path"]).resolve() == requested_path
                        and candidate.get("chart_index") == chart_index
                    ),
                    None,
                )
                if row is None:
                    raise ValueError("所选谱面不在当前曲库中，请重新扫描目录")
                if body.get("song_id") != row["song_id"]:
                    raise ValueError("歌曲编号与所选谱面不匹配")
                playlist = self.playlist_store.add_item(
                    unquote(item_match.group(1)),
                    {
                        "song_id": row["song_id"],
                        "chart_path": row["chart_path"],
                        "chart_index": chart_index,
                        "title": row["title"],
                        "artist": row["artist"],
                        "difficulty": row["difficulty"],
                        "format": row["format"],
                        "audio_path": row.get("audio_path"),
                        "audio_exists": row.get("audio_exists", False),
                    },
                )
            except KeyError as error:
                self._json(404, {"error": str(error)})
                return
            except (OSError, TypeError, ValueError) as error:
                self._json(400, {"error": str(error)})
                return
            self._json(200, playlist)
            return
        if request_path not in {"/api/roots", "/api/rescan", "/api/lyrics"}:
            self.send_error(404)
            return
        try:
            if request_path == "/api/roots":
                path = self._body().get("path")
                if not isinstance(path, str) or not path.strip():
                    raise ValueError("path is required")
                snapshot = self.library_store.add_root(path.strip())
            elif request_path == "/api/lyrics":
                body = self._body()
                if "offset_ms" in body:
                    try:
                        lyrics = self.lyrics_store.set_offset(body.get("song_id"), body.get("offset_ms"))
                    except KeyError as error:
                        raise ValueError("这首歌尚未导入歌词") from error
                else:
                    lyrics = self.lyrics_store.save(body.get("song_id"), body.get("lrc_text"))
                self._json(200, self._lyrics_payload(lyrics))
                return
            else:
                snapshot = self.library_store.rescan()
        except (OSError, TypeError, ValueError) as error:
            self._json(400, {"error": str(error)})
            return
        self._json(200, snapshot)

    def do_PATCH(self) -> None:
        request_path = urlsplit(self.path).path
        try:
            body = self._body()
            if request_path == "/api/playlists/preferences":
                enabled = self.playlist_store.set_auto_advance(body.get("auto_advance"))
                self._json(200, {"auto_advance": enabled})
                return
            match = re.fullmatch(r"/api/playlists/([^/]+)(/items/order)?", request_path)
            if not match:
                self._json(404, {"error": "找不到该接口"})
                return
            playlist_id = unquote(match.group(1))
            if match.group(2):
                from_index, to_index = body.get("from_index"), body.get("to_index")
                if any(not isinstance(index, int) or isinstance(index, bool) for index in (from_index, to_index)):
                    raise ValueError("排序位置必须是整数")
                playlist = self.playlist_store.move_item(playlist_id, from_index, to_index)
            else:
                playlist = self.playlist_store.rename_playlist(playlist_id, body.get("name"))
        except KeyError as error:
            self._json(404, {"error": str(error)})
            return
        except IndexError as error:
            self._json(400, {"error": str(error)})
            return
        except (OSError, TypeError, ValueError) as error:
            self._json(400, {"error": str(error)})
            return
        self._json(200, playlist)

    def do_DELETE(self) -> None:
        request_path = urlsplit(self.path).path
        item_match = re.fullmatch(r"/api/playlists/([^/]+)/items", request_path)
        if item_match:
            try:
                body = self._body()
                chart_path = body.get("chart_path")
                if not isinstance(chart_path, str) or not chart_path.strip():
                    raise ValueError("必须提供谱面路径")
                chart_index = body.get("chart_index")
                playlist = self.playlist_store.remove_item(unquote(item_match.group(1)), chart_path, chart_index)
            except KeyError as error:
                self._json(404, {"error": str(error)})
                return
            except (OSError, TypeError, ValueError) as error:
                self._json(400, {"error": str(error)})
                return
            self._json(200, playlist)
            return
        if request_path not in {"/api/roots", "/api/lyrics"}:
            self.send_error(404)
            return
        try:
            body = self._body()
            if request_path == "/api/lyrics":
                self.lyrics_store.remove(body.get("song_id"))
                self._json(200, {"lyrics": None})
                return
            path = body.get("path")
            if not isinstance(path, str) or not path.strip():
                raise ValueError("path is required")
            snapshot = self.library_store.remove_root(path.strip())
        except (OSError, TypeError, ValueError) as error:
            self._json(400, {"error": str(error)})
            return
        self._json(200, snapshot)

    def _query_song_id(self) -> str:
        values = parse_qs(urlsplit(self.path).query, keep_blank_values=True).get("song_id", [])
        if len(values) != 1 or not values[0]:
            raise ValueError("必须提供唯一的 song_id")
        return values[0]

    @staticmethod
    def _lyrics_payload(lyrics: dict | None) -> dict:
        lines = parse_lrc(lyrics["lrc_text"]) if lyrics else []
        return {"lyrics": lyrics, "lines": lines}

    def log_message(self, format: str, *args: object) -> None:
        # Keep chart folder paths out of normal request logs.
        if not self.path.startswith("/api/audio?") and not self.path.startswith("/api/chart?"):
            super().log_message(format, *args)


class ChineseArgumentParser(argparse.ArgumentParser):
    def format_usage(self) -> str:
        return super().format_usage().replace("usage: ", "用法：", 1)

    def format_help(self) -> str:
        return super().format_help().replace("usage: ", "用法：", 1)


def main(argv: list[str] | None = None) -> int:
    parser = ChineseArgumentParser(
        description="启动本机曲库浏览器，管理谱面和同步歌词。",
        usage="%(prog)s [--port 端口] [--player-url 地址]",
        add_help=False,
    )
    parser._optionals.title = "选项"
    parser.add_argument("-h", "--help", action="help", help="显示此帮助信息并退出")
    parser.add_argument("--port", metavar="端口", type=int, default=8768, help="本机 HTTP 端口（默认：8768）")
    parser.add_argument(
        "--player-url",
        default="http://127.0.0.1:8765/",
        metavar="地址",
        help="启动按钮使用的 Ghost Race 地址",
    )
    args = parser.parse_args(argv)

    handler = partial(
        SongLibraryHandler,
        directory=str(TOOL_DIR),
        library_store=LibraryStore(),
        player_url=args.player_url,
    )
    server = ThreadingHTTPServer(("127.0.0.1", args.port), handler)
    print(f"ManiaForge 曲库已启动：http://127.0.0.1:{server.server_port}/")
    print(f"Ghost Race 启动地址：{args.player_url}")
    print("按 Ctrl+C 停止。")
    try:
        server.serve_forever()
    except KeyboardInterrupt:
        pass
    finally:
        server.server_close()
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
