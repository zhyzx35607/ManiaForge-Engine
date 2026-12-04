"""Serve the local timing wizard and persist ManiaForge's shared timing preference."""

import argparse
import json
import math
import os
import tempfile
import webbrowser
from http.server import BaseHTTPRequestHandler, HTTPServer
from pathlib import Path

ROOT = Path(__file__).resolve().parent


def settings_path():
    configured = os.environ.get("MANIAFORGE_SETTINGS_PATH")
    if configured:
        return Path(configured)
    root = os.environ.get("XDG_CONFIG_HOME")
    if root:
        return Path(root) / "maniaforge" / "settings.json"
    root = os.environ.get("APPDATA")
    if root:
        return Path(root) / "ManiaForge" / "settings.json"
    root = os.environ.get("HOME")
    if not root:
        raise RuntimeError("set MANIAFORGE_SETTINGS_PATH or a user config directory")
    return Path(root) / ".config" / "maniaforge" / "settings.json"


def read_preferences():
    path = settings_path()
    try:
        preferences = json.loads(path.read_text(encoding="utf-8"))
    except FileNotFoundError:
        preferences = {}
    version = preferences.get("schema_version", 1) if isinstance(preferences, dict) else None
    if isinstance(version, bool) or not isinstance(version, int) or version != 1:
        raise ValueError("unsupported or malformed ManiaForge settings")
    settings = {
        "schema_version": 1,
        "timing_offset_ms": preferences.get("timing_offset_ms", 0.0),
        "previous_timing_offset_ms": preferences.get("previous_timing_offset_ms", 0.0),
    }
    for name in ("timing_offset_ms", "previous_timing_offset_ms"):
        value = settings[name]
        if (
            isinstance(value, bool)
            or not isinstance(value, (int, float))
            or not math.isfinite(value)
        ):
            raise ValueError(f"{name} must be finite milliseconds")
        settings[name] = float(value)
    return settings


def write_preferences(preferences):
    path = settings_path()
    path.parent.mkdir(parents=True, exist_ok=True)
    with tempfile.NamedTemporaryFile(
        mode="w",
        encoding="utf-8",
        dir=path.parent,
        prefix="settings-",
        suffix=".tmp",
        delete=False,
    ) as stream:
        temporary = Path(stream.name)
        json.dump(preferences, stream, indent=2)
        stream.write("\n")
    try:
        os.replace(temporary, path)
    finally:
        temporary.unlink(missing_ok=True)


class Handler(BaseHTTPRequestHandler):
    def _send(self, status, content_type, body):
        self.send_response(status)
        self.send_header("Content-Type", content_type)
        self.send_header("Cache-Control", "no-store")
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)

    def _json(self, status, value):
        body = json.dumps(value).encode("utf-8")
        self._send(status, "application/json; charset=utf-8", body)

    def do_GET(self):
        if self.path == "/api/settings":
            try:
                self._json(200, read_preferences())
            except (OSError, ValueError, json.JSONDecodeError, RuntimeError) as error:
                self._json(500, {"error": str(error)})
            return
        if self.path in ("/", "/index.html"):
            self._send(
                200, "text/html; charset=utf-8", (ROOT / "index.html").read_bytes()
            )
            return
        self._json(404, {"error": "not found"})

    def do_POST(self):
        if self.path not in ("/api/save", "/api/restore"):
            self._json(404, {"error": "not found"})
            return
        try:
            preferences = read_preferences()
            if self.path == "/api/save":
                length = int(self.headers.get("Content-Length", "0"))
                if length > 4096:
                    raise ValueError("request is too large")
                request = json.loads(self.rfile.read(length))
                value = (
                    request.get("timing_offset_ms")
                    if isinstance(request, dict)
                    else None
                )
                if (
                    isinstance(value, bool)
                    or not isinstance(value, (int, float))
                    or not math.isfinite(value)
                ):
                    raise ValueError("timing_offset_ms must be finite milliseconds")
                preferences["previous_timing_offset_ms"] = preferences[
                    "timing_offset_ms"
                ]
                preferences["timing_offset_ms"] = float(value)
            else:
                preferences["timing_offset_ms"] = preferences[
                    "previous_timing_offset_ms"
                ]
            write_preferences(preferences)
            self._json(200, preferences)
        except (OSError, ValueError, json.JSONDecodeError, RuntimeError) as error:
            self._json(400, {"error": str(error)})

    def log_message(self, format_string, *args):
        pass


def main():
    parser = argparse.ArgumentParser(
        description="Run the local ManiaForge tap-along calibration wizard"
    )
    parser.add_argument("--port", type=int, default=8765)
    parser.add_argument(
        "--no-browser",
        action="store_true",
        help="print the URL without opening a browser",
    )
    args = parser.parse_args()
    server = HTTPServer(("127.0.0.1", args.port), Handler)
    url = f"http://127.0.0.1:{server.server_port}/"
    print(f"ManiaForge timing calibration is ready at {url}", flush=True)
    if not args.no_browser:
        webbrowser.open(url)
    try:
        server.serve_forever()
    except KeyboardInterrupt:
        print("\nCalibration server stopped.")
    finally:
        server.server_close()


if __name__ == "__main__":
    main()
