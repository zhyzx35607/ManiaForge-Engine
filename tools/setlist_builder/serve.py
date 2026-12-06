#!/usr/bin/env python3
"""Run the local Mania practice setlist builder."""

from __future__ import annotations

import argparse
import json
import sys
from functools import partial
from http.server import SimpleHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path
from urllib.parse import parse_qs, unquote, urlsplit


TOOL_DIR = Path(__file__).resolve().parent
REPO_ROOT = TOOL_DIR.parents[1]
GHOST_RACE_DIR = REPO_ROOT / "tools" / "ghost_race"
EDITOR_DIR = REPO_ROOT / "tools" / "chart_editor"
DEFAULT_BROWSE = REPO_ROOT / "tools" / "difficulty_arranger" / "fixtures"
sys.path.insert(0, str(REPO_ROOT))

from tools.personal_records.store import save_play  # noqa: E402
from tools.setlist_builder.setlist_store import (  # noqa: E402
    MAX_SETLIST_BYTES,
    SUPPORTED_SUFFIXES,
    browse_folder,
    get_setlist,
    list_setlists,
    save_setlist,
)


class SetlistHandler(SimpleHTTPRequestHandler):
    storage_dir = TOOL_DIR / "setlists"

    def translate_path(self, path: str) -> str:
        request_path = unquote(urlsplit(path).path)
        if request_path == "/section-practice/state.js":
            return str(REPO_ROOT / "tools" / "section_practice" / "state.js")
        section_sample = {
            "/section-practice/fixtures/loop-study.osu": "loop-study.osu",
            "/section-practice/fixtures/loop-study.wav": "loop-study.wav",
        }
        if request_path in section_sample:
            return str(REPO_ROOT / "tools" / "section_practice" / "fixtures" / section_sample[request_path])
        if request_path in ("/player", "/player/"):
            return str(GHOST_RACE_DIR / "index.html")
        if request_path.startswith("/player/"):
            return self._static_asset(GHOST_RACE_DIR, request_path.removeprefix("/player/"))
        if request_path in ("/editor", "/editor/"):
            return str(EDITOR_DIR / "index.html")
        if request_path.startswith("/editor/"):
            return self._static_asset(EDITOR_DIR, request_path.removeprefix("/editor/"))
        return super().translate_path(request_path)

    @staticmethod
    def _static_asset(root: Path, relative: str) -> str:
        target = (root / relative).resolve()
        try:
            target.relative_to(root.resolve())
        except ValueError:
            return str(root / "missing-asset")
        return str(target)

    def _json(self, status: int, value: dict) -> None:
        encoded = json.dumps(value, ensure_ascii=False).encode("utf-8")
        self.send_response(status)
        self.send_header("Content-Type", "application/json; charset=utf-8")
        self.send_header("Content-Length", str(len(encoded)))
        self.end_headers()
        self.wfile.write(encoded)

    def do_GET(self) -> None:
        parsed = urlsplit(self.path)
        query = parse_qs(parsed.query)
        try:
            if parsed.path == "/api/browse":
                folder = query.get("path", [str(DEFAULT_BROWSE)])[0]
                self._json(200, browse_folder(folder))
                return
            if parsed.path == "/api/setlists":
                self._json(200, {"setlists": list_setlists(self.storage_dir)})
                return
            if parsed.path == "/api/setlist":
                name = query.get("name", [""])[0]
                setlist = get_setlist(name, self.storage_dir)
                if setlist is None:
                    self._json(404, {"error": "Setlist not found."})
                else:
                    self._json(200, {"setlist": setlist})
                return
            if parsed.path == "/api/chart":
                raw_path = query.get("path", [""])[0]
                chart_path = Path(raw_path).expanduser().resolve()
                if chart_path.suffix.lower() not in SUPPORTED_SUFFIXES or not chart_path.is_file():
                    self._json(404, {"error": "Chart file not found."})
                    return
                data = chart_path.read_bytes()
                if len(data) > MAX_SETLIST_BYTES * 16:
                    self._json(413, {"error": "Chart file is too large."})
                    return
                self._json(200, {"text": data.decode("utf-8-sig")})
                return
        except (OSError, UnicodeError, ValueError, json.JSONDecodeError) as error:
            self._json(400, {"error": str(error)})
            return
        super().do_GET()

    def _request_json(self) -> object:
        length = int(self.headers.get("Content-Length", "0"))
        if length <= 0 or length > MAX_SETLIST_BYTES:
            raise ValueError("request body must be between 1 byte and 1 MB")
        return json.loads(self.rfile.read(length))

    def do_PUT(self) -> None:
        if urlsplit(self.path).path != "/api/setlist":
            self.send_error(404)
            return
        try:
            setlist = save_setlist(self._request_json(), self.storage_dir)
        except (OSError, TypeError, ValueError, json.JSONDecodeError) as error:
            self._json(400, {"error": str(error)})
            return
        self._json(200, {"setlist": setlist})

    def do_POST(self) -> None:
        route = urlsplit(self.path).path
        if route == "/api/results":
            try:
                body = self._request_json()
                play = body.get("play", body) if isinstance(body, dict) else body
                result = save_play(play, Path(self.storage_dir) / "practice-records.json")
            except (OSError, TypeError, ValueError, json.JSONDecodeError) as error:
                self._json(400, {"error": str(error)})
                return
            self._json(201, {"play": result})
            return
        self.send_error(404)


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--host", default="127.0.0.1", help="bind address (default: loopback only)")
    parser.add_argument("--port", type=int, default=8767, help="HTTP port (default: 8767)")
    parser.add_argument("--data-dir", type=Path, help="where saved setlists and practice results are kept")
    args = parser.parse_args()
    storage_dir = (args.data_dir or TOOL_DIR / "setlists").expanduser().resolve()
    handler = type("ConfiguredSetlistHandler", (SetlistHandler,), {"storage_dir": storage_dir})
    server = ThreadingHTTPServer((args.host, args.port), partial(handler, directory=str(TOOL_DIR)))
    print(f"Mania Setlist Builder ready at http://{args.host}:{server.server_port}/")
    print(f"Saved sessions: {storage_dir}")
    print("Press Ctrl+C to stop.")
    try:
        server.serve_forever()
    except KeyboardInterrupt:
        pass
    finally:
        server.server_close()


if __name__ == "__main__":
    main()
