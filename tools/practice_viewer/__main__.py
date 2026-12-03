from __future__ import annotations

import argparse
import json
import mimetypes
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path
from urllib.parse import unquote, urlsplit

from . import parse_chart


STATIC_ROOT = Path(__file__).with_name("static")
STATIC_FILES = {"index.html", "player.js", "style.css"}
CHUNK_SIZE = 64 * 1024


class PracticeViewerHandler(BaseHTTPRequestHandler):
    server: "PracticeViewerServer"

    def do_GET(self) -> None:
        self._dispatch(include_body=True)

    def do_HEAD(self) -> None:
        self._dispatch(include_body=False)

    def _dispatch(self, include_body: bool) -> None:
        request_path = unquote(urlsplit(self.path).path)
        if request_path in ("/", "/index.html"):
            self._serve_file(STATIC_ROOT / "index.html", include_body)
        elif request_path in ("/static/player.js", "/static/style.css"):
            filename = request_path.rsplit("/", 1)[-1]
            if filename not in STATIC_FILES:
                self.send_error(404)
                return
            self._serve_file(STATIC_ROOT / filename, include_body)
        elif request_path == "/chart.json":
            self._serve_json(self.server.chart_data, include_body)
        elif request_path == "/audio":
            self._serve_file(self.server.audio_path, include_body, allow_range=True)
        else:
            self.send_error(404)

    def _serve_json(self, data: dict, include_body: bool) -> None:
        body = json.dumps(data, separators=(",", ":")).encode("utf-8")
        self.send_response(200)
        self.send_header("Content-Type", "application/json; charset=utf-8")
        self.send_header("Content-Length", str(len(body)))
        self.send_header("Cache-Control", "no-store")
        self.end_headers()
        if include_body:
            self.wfile.write(body)

    def _serve_file(self, path: Path, include_body: bool, allow_range: bool = False) -> None:
        try:
            file_size = path.stat().st_size
        except OSError:
            self.send_error(404)
            return

        range_header = self.headers.get("Range") if allow_range else None
        byte_range = self._parse_range(range_header, file_size) if range_header else None
        if range_header and byte_range is None:
            self.send_response(416)
            self.send_header("Content-Range", f"bytes */{file_size}")
            self.send_header("Content-Length", "0")
            self.end_headers()
            return

        if byte_range:
            start, end = byte_range
            status = 206
        else:
            start, end = 0, file_size - 1
            status = 200
        content_length = max(0, end - start + 1)
        content_type = mimetypes.guess_type(path.name)[0] or "application/octet-stream"
        self.send_response(status)
        self.send_header("Content-Type", content_type)
        self.send_header("Content-Length", str(content_length))
        if allow_range:
            self.send_header("Accept-Ranges", "bytes")
        if byte_range:
            self.send_header("Content-Range", f"bytes {start}-{end}/{file_size}")
        self.end_headers()

        if not include_body or content_length == 0:
            return
        with path.open("rb") as source:
            source.seek(start)
            remaining = content_length
            while remaining:
                chunk = source.read(min(CHUNK_SIZE, remaining))
                if not chunk:
                    break
                self.wfile.write(chunk)
                remaining -= len(chunk)

    @staticmethod
    def _parse_range(header: str | None, file_size: int) -> tuple[int, int] | None:
        if not header or not header.startswith("bytes=") or "," in header or file_size == 0:
            return None
        bounds = header[6:].split("-", 1)
        if len(bounds) != 2:
            return None
        try:
            if bounds[0]:
                start = int(bounds[0])
                end = int(bounds[1]) if bounds[1] else file_size - 1
            else:
                suffix_length = int(bounds[1])
                if suffix_length <= 0:
                    return None
                start = max(0, file_size - suffix_length)
                end = file_size - 1
        except ValueError:
            return None
        if start < 0 or start >= file_size or end < start:
            return None
        return start, min(end, file_size - 1)

    def log_message(self, format: str, *args: object) -> None:
        print(f"{self.address_string()} - {format % args}")


class PracticeViewerServer(ThreadingHTTPServer):
    daemon_threads = True
    allow_reuse_address = True

    def __init__(self, address: tuple[str, int], chart_data: dict, audio_path: Path):
        self.chart_data = chart_data
        self.audio_path = audio_path
        super().__init__(address, PracticeViewerHandler)


def main() -> None:
    parser = argparse.ArgumentParser(description="Preview and practice osu!mania chart passages locally.")
    parser.add_argument("--chart", required=True, type=Path, help="path to a 4-key or 7-key .osu chart")
    parser.add_argument("--audio", required=True, type=Path, help="path to the chart audio file")
    parser.add_argument("--port", type=int, default=0, help="local web server port (default: choose an available port)")
    args = parser.parse_args()

    chart_path = args.chart.expanduser().resolve(strict=True)
    audio_path = args.audio.expanduser().resolve(strict=True)
    if not chart_path.is_file() or not audio_path.is_file():
        parser.error("--chart and --audio must refer to files")
    chart_data = parse_chart(chart_path)
    with PracticeViewerServer(("127.0.0.1", args.port), chart_data, audio_path) as server:
        address, port = server.server_address
        print(f"Practice viewer running at http://{address}:{port}/", flush=True)
        try:
            server.serve_forever()
        except KeyboardInterrupt:
            print("Practice viewer stopped.")


if __name__ == "__main__":
    main()
