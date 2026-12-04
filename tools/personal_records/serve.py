#!/usr/bin/env python3
"""Serve the local Personal Records dashboard and its JSON API."""

from __future__ import annotations

import argparse
import json
from functools import partial
from http.server import SimpleHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path
from urllib.parse import urlsplit

from store import import_plays, read_records, save_play


TOOL_DIR = Path(__file__).resolve().parent


class RecordsHandler(SimpleHTTPRequestHandler):
    def __init__(self, *args, **kwargs):
        super().__init__(*args, directory=str(TOOL_DIR), **kwargs)

    def do_GET(self) -> None:
        if urlsplit(self.path).path != "/api/records":
            return super().do_GET()
        try:
            self._json_response(200, read_records())
        except (OSError, ValueError) as error:
            self._json_response(500, {"error": str(error)})

    def do_POST(self) -> None:
        route = urlsplit(self.path).path
        if route not in {"/api/import", "/api/results"}:
            self._json_response(404, {"error": "Unknown API route."})
            return
        try:
            length = int(self.headers.get("Content-Length", "0"))
            if length <= 0 or length > 2_000_000:
                raise ValueError("Request body must be between 1 byte and 2 MB.")
            body = json.loads(self.rfile.read(length))
            if route == "/api/import":
                imported = import_plays(body.get("plays", []))
                self._json_response(200, {"imported": len(imported), "plays": imported})
            else:
                play = save_play(body["play"])
                self._json_response(201, {"play": play})
        except (KeyError, TypeError, ValueError, json.JSONDecodeError) as error:
            self._json_response(400, {"error": str(error)})
        except OSError as error:
            self._json_response(500, {"error": str(error)})

    def _json_response(self, status: int, payload: object) -> None:
        encoded = json.dumps(payload, ensure_ascii=False).encode("utf-8")
        self.send_response(status)
        self.send_header("Content-Type", "application/json; charset=utf-8")
        self.send_header("Content-Length", str(len(encoded)))
        self.send_header("Cache-Control", "no-store")
        self.end_headers()
        self.wfile.write(encoded)


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--host", default="127.0.0.1", help="bind address (default: loopback only)")
    parser.add_argument("--port", type=int, default=8766, help="HTTP port (default: 8766)")
    args = parser.parse_args()

    server = ThreadingHTTPServer((args.host, args.port), partial(RecordsHandler))
    print(f"ManiaForge Personal Records ready at http://{args.host}:{server.server_port}/")
    print("Press Ctrl+C to stop.")
    try:
        server.serve_forever()
    except KeyboardInterrupt:
        pass
    finally:
        server.server_close()


if __name__ == "__main__":
    main()
