"""Serve a local chart and audio file to the practice viewer."""

from __future__ import annotations

import argparse
import json
import mimetypes
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path
from urllib.parse import urlsplit

from .reader import read_chart


TOOL_DIR = Path(__file__).resolve().parent
STATIC_FILES = {
    "/": ("index.html", "text/html; charset=utf-8"),
    "/index.html": ("index.html", "text/html; charset=utf-8"),
    "/app.js": ("app.js", "text/javascript; charset=utf-8"),
    "/styles.css": ("styles.css", "text/css; charset=utf-8"),
}


def make_handler(chart: dict, audio_path: Path):
    class PracticeViewerHandler(BaseHTTPRequestHandler):
        server_version = "ManiaPracticeViewer/1.0"

        def do_GET(self) -> None:
            request_path = urlsplit(self.path).path
            if request_path in STATIC_FILES:
                filename, content_type = STATIC_FILES[request_path]
                body = (TOOL_DIR / filename).read_bytes()
                self._send(200, content_type, body)
            elif request_path == "/api/chart":
                body = json.dumps({
                    "chart": chart,
                    "audio_url": "/audio",
                    "audio_name": audio_path.name,
                }).encode("utf-8")
                self._send(200, "application/json; charset=utf-8", body)
            elif request_path == "/audio":
                self._send_audio()
            else:
                self.send_error(404)

        def do_HEAD(self) -> None:
            request_path = urlsplit(self.path).path
            if request_path == "/audio":
                self._send_audio(send_body=False)
            elif request_path in STATIC_FILES:
                filename, content_type = STATIC_FILES[request_path]
                body = (TOOL_DIR / filename).read_bytes()
                self._send(200, content_type, body, send_body=False)
            else:
                self.send_error(404)

        def _send(self, status: int, content_type: str, payload: bytes, *, send_body: bool = True) -> None:
            self.send_response(status)
            self.send_header("Content-Type", content_type)
            self.send_header("Content-Length", str(len(payload)))
            self.send_header("Cache-Control", "no-store")
            self.end_headers()
            if send_body:
                self.wfile.write(payload)

        def _send_audio(self, *, send_body: bool = True) -> None:
            size = audio_path.stat().st_size
            start, end, status = 0, size - 1, 200
            requested = self.headers.get("Range")
            if requested:
                try:
                    unit, interval = requested.split("=", 1)
                    first, last = interval.split("-", 1)
                    if unit != "bytes" or "," in interval or size == 0:
                        raise ValueError
                    if first:
                        start = int(first)
                        end = min(int(last), size - 1) if last else size - 1
                    else:
                        suffix = int(last)
                        if suffix <= 0:
                            raise ValueError
                        start = max(0, size - suffix)
                    if start < 0 or start >= size or end < start:
                        raise ValueError
                    status = 206
                except ValueError:
                    self.send_response(416)
                    self.send_header("Content-Range", f"bytes */{size}")
                    self.send_header("Content-Length", "0")
                    self.end_headers()
                    return

            length = max(0, end - start + 1)
            mime_type = mimetypes.guess_type(audio_path.name)[0] or "application/octet-stream"
            self.send_response(status)
            self.send_header("Content-Type", mime_type)
            self.send_header("Content-Length", str(length))
            self.send_header("Accept-Ranges", "bytes")
            self.send_header("Cache-Control", "no-store")
            if status == 206:
                self.send_header("Content-Range", f"bytes {start}-{end}/{size}")
            self.end_headers()
            if send_body:
                with audio_path.open("rb") as audio:
                    audio.seek(start)
                    remaining = length
                    while remaining:
                        chunk = audio.read(min(64 * 1024, remaining))
                        if not chunk:
                            break
                        self.wfile.write(chunk)
                        remaining -= len(chunk)

        def log_message(self, format: str, *args) -> None:
            return

    return PracticeViewerHandler


def main(argv: list[str] | None = None) -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--chart", required=True, type=Path, help="local osu!mania .osu chart")
    parser.add_argument("--audio", required=True, type=Path, help="local chart audio file")
    parser.add_argument("--port", type=int, default=8768, help="local port (default: 8768)")
    args = parser.parse_args(argv)

    chart_path = args.chart.expanduser().resolve()
    audio_path = args.audio.expanduser().resolve()
    if not chart_path.is_file():
        parser.error(f"chart file not found: {chart_path}")
    if not audio_path.is_file():
        parser.error(f"audio file not found: {audio_path}")
    try:
        chart = read_chart(chart_path)
    except ValueError as error:
        parser.error(str(error))
    if not 1 <= args.port <= 65535:
        parser.error("port must be between 1 and 65535")

    server = ThreadingHTTPServer(("127.0.0.1", args.port), make_handler(chart, audio_path))
    print(f"Mania practice viewer ready at http://127.0.0.1:{server.server_port}/")
    print("Press Ctrl+C to stop.")
    try:
        server.serve_forever()
    except KeyboardInterrupt:
        pass
    finally:
        server.server_close()


if __name__ == "__main__":
    main()
