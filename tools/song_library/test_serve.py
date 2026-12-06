from __future__ import annotations

import json
import tempfile
import threading
import unittest
from functools import partial
from http.server import ThreadingHTTPServer
from pathlib import Path
from urllib.error import HTTPError
from urllib.parse import quote
from urllib.request import Request, urlopen

from tools.song_library.serve import SongLibraryHandler
from tools.song_library.store import LibraryStore


def chart_text() -> str:
    return """osu file format v14

[General]
AudioFilename: track.wav
Mode: 3

[Metadata]
Title:Library Smoke
Artist:Original
Creator:Mapper
Version:Easy

[Difficulty]
CircleSize:4

[HitObjects]
64,192,1000,1,0
"""


class SongLibraryServeTests(unittest.TestCase):
    def setUp(self) -> None:
        self.temp = tempfile.TemporaryDirectory()
        base = Path(self.temp.name)
        self.root = base / "charts"
        self.root.mkdir()
        self.chart = self.root / "smoke.osu"
        self.chart.write_text(chart_text(), encoding="utf-8")
        self.audio = self.root / "track.wav"
        self.audio.write_bytes(b"RIFF0123456789")
        self.store = LibraryStore(base / "settings.json")
        handler = partial(
            SongLibraryHandler,
            directory=str(Path(__file__).resolve().parent),
            library_store=self.store,
            player_url="http://127.0.0.1:8765/",
        )
        self.server = ThreadingHTTPServer(("127.0.0.1", 0), handler)
        self.thread = threading.Thread(target=self.server.serve_forever, daemon=True)
        self.thread.start()
        self.base_url = f"http://127.0.0.1:{self.server.server_port}"

    def tearDown(self) -> None:
        self.server.shutdown()
        self.server.server_close()
        self.thread.join(timeout=2)
        self.temp.cleanup()

    def call(self, path: str, *, method: str = "GET", value: dict | None = None, headers: dict | None = None):
        data = json.dumps(value).encode("utf-8") if value is not None else None
        request = Request(self.base_url + path, data=data, method=method, headers=headers or {})
        return urlopen(request)

    def test_root_api_serves_indexed_chart_and_audio_then_forgets_only_root(self) -> None:
        with self.call("/api/config") as response:
            self.assertEqual(json.load(response)["player_url"], "http://127.0.0.1:8765/")

        with self.call("/api/roots", method="POST", value={"path": str(self.root)}, headers={"Content-Type": "application/json"}) as response:
            snapshot = json.load(response)
        self.assertEqual(len(snapshot["rows"]), 1)
        self.assertEqual(snapshot["rows"][0]["title"], "Library Smoke")

        with self.call(f"/api/chart?path={quote(str(self.chart))}") as response:
            self.assertIn("Title:Library Smoke", response.read().decode("utf-8"))
        with self.call(f"/api/audio?path={quote(str(self.audio))}", headers={"Range": "bytes=0-3"}) as response:
            self.assertEqual(response.status, 206)
            self.assertEqual(response.read(), b"RIFF")

        with self.assertRaises(HTTPError) as error:
            self.call(f"/api/chart?path={quote(str(Path(self.temp.name) / 'outside.osu'))}")
        self.assertEqual(error.exception.code, 404)

        with self.call("/api/roots", method="DELETE", value={"path": str(self.root)}, headers={"Content-Type": "application/json"}) as response:
            snapshot = json.load(response)
        self.assertEqual(snapshot["roots"], [])
        self.assertTrue(self.chart.is_file())
        self.assertTrue(self.audio.is_file())

    def test_stepmania_launch_converts_the_selected_notes_block(self) -> None:
        sm = self.root / "steps.sm"
        sm.write_text(
            "#TITLE:Step Garden;\n#ARTIST:Original;\n#BPMS:0=120;\n"
            "#NOTES:\ndance-single:\nMapper:\nEasy:\n1:\n0,0,0,0,0:\n0000\n1000\n;\n"
            "#NOTES:\ndance-single:\nMapper:\nHard:\n1:\n0,0,0,0,0:\n0000\n0100\n;\n",
            encoding="utf-8",
        )
        with self.call("/api/roots", method="POST", value={"path": str(self.root)}, headers={"Content-Type": "application/json"}):
            pass
        with self.call(f"/api/chart?path={quote(str(sm))}&chart_index=2") as response:
            converted = response.read().decode("utf-8")
        self.assertIn("Version:Hard", converted)
        self.assertNotIn("Version:Easy", converted)


if __name__ == "__main__":
    unittest.main()
