#!/usr/bin/env python3
"""Serve the local Mania song library browser."""

from __future__ import annotations

import argparse
import json
import mimetypes
import re
import subprocess
import sys
import tempfile
from functools import partial
from http.server import SimpleHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path
from urllib.parse import parse_qs, urlsplit


TOOL_DIR = Path(__file__).resolve().parent
REPO_ROOT = TOOL_DIR.parents[1]
sys.path.insert(0, str(REPO_ROOT))

from tools.song_library.store import LibraryStore  # noqa: E402
from tools.lrc_lyrics.store import LyricsStore  # noqa: E402


MAX_REQUEST_BYTES = 128 * 1024
MAX_CHART_BYTES = 16 * 1024 * 1024
SM_NOTES = re.compile(r"#NOTES\s*:\s*.*?;", re.IGNORECASE | re.DOTALL)


class SongLibraryHandler(SimpleHTTPRequestHandler):
    def __init__(self, *args, library_store: LibraryStore, lyrics_store: LyricsStore | None = None, player_url: str, **kwargs):
        self.library_store = library_store
        self.lyrics_store = lyrics_store or LyricsStore()
        self.player_url = player_url.rstrip("/") + "/"
        super().__init__(*args, **kwargs)

    def _json(self, status: int, value: dict) -> None:
        encoded = json.dumps(value, ensure_ascii=False).encode("utf-8")
        self.send_response(status)
        self.send_header("Content-Type", "application/json; charset=utf-8")
        self.send_header("Content-Length", str(len(encoded)))
        self.send_header("Cache-Control", "no-store")
        self.end_headers()
        self.wfile.write(encoded)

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
            timeout=120,
            check=False,
        )
        if converted.returncode:
            lines = [line.strip() for line in converted.stderr.splitlines() if line.strip()]
            detail = next((line.partition(":")[2].strip() for line in lines if line.startswith("mania-chart-converter:")), "chart conversion failed")
            raise RuntimeError(detail)
        return converted.stdout.encode("utf-8")

    def do_GET(self) -> None:
        request = urlsplit(self.path)
        if request.path == "/api/lyrics":
            try:
                self._json(200, {"lyrics": self.lyrics_store.get(self._query_song_id())})
            except (OSError, ValueError) as error:
                self._json(400, {"error": str(error)})
            return
        if request.path == "/api/config":
            self._json(200, {"player_url": self.player_url})
            return
        if request.path == "/api/library":
            try:
                self._json(200, self.library_store.snapshot())
            except (OSError, ValueError) as error:
                self._json(500, {"error": str(error)})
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
                self._json(200, {"lyrics": lyrics})
                return
            else:
                snapshot = self.library_store.rescan()
        except (OSError, TypeError, ValueError) as error:
            self._json(400, {"error": str(error)})
            return
        self._json(200, snapshot)

    def do_DELETE(self) -> None:
        request_path = urlsplit(self.path).path
        if request_path not in {"/api/roots", "/api/lyrics"}:
            self.send_error(404)
            return
        try:
            body = self._body()
            if request_path == "/api/lyrics":
                self.lyrics_store.remove(body.get("song_id"))
                self._json(200, {"lyrics": None})
                return
            else:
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

    def log_message(self, format: str, *args: object) -> None:
        # Keep chart folder paths out of normal request logs.
        if not self.path.startswith("/api/audio?") and not self.path.startswith("/api/chart?"):
            super().log_message(format, *args)


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(
        description="启动本机曲库浏览器，管理谱面和同步歌词。",
        usage="用法：%(prog)s [--port 端口] [--player-url 地址]",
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
