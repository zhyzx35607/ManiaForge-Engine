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
from tools.lrc_lyrics.store import LyricsStore
from tools.playlists.store import PlaylistStore
from tools.score_history.store import import_results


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
        self.lyrics_store = LyricsStore(base / "lyrics.json")
        self.playlist_path = base / "playlists.json"
        self.playlists = PlaylistStore(self.playlist_path)
        self.score_history_path = base / "scores.json"
        handler = partial(
            SongLibraryHandler,
            directory=str(Path(__file__).resolve().parent),
            library_store=self.store,
            lyrics_store=self.lyrics_store,
            playlist_store=self.playlists,
            player_url="http://127.0.0.1:8765/",
            score_history_path=self.score_history_path,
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

    def test_library_exposes_best_and_recent_scores_for_each_song_difficulty(self) -> None:
        with self.call("/api/roots", method="POST", value={"path": str(self.root)}, headers={"Content-Type": "application/json"}) as response:
            row = json.load(response)["rows"][0]

        def result(song_id: str, difficulty: str, score: int, played_at: str) -> dict:
            return {
                "song_id": song_id,
                "chart": {"title": "Library Smoke", "artist": "Original", "difficulty": difficulty, "keys": 4, "objects": 1, "duration_ms": 1000},
                "player": {"score": score, "accuracy": 0.98, "combo": 1},
                "played_at": played_at,
            }

        import_results([
            result(row["song_id"], "Easy", 700000, "2025-01-01T00:00:00Z"),
            result(row["song_id"], "Easy", 950000, "2025-02-01T00:00:00Z"),
            result(row["song_id"], "Easy", 820000, "2025-03-01T00:00:00Z"),
            result(row["song_id"], "Hard", 990000, "2025-04-01T00:00:00Z"),
            result("another-song", "Easy", 1000000, "2025-05-01T00:00:00Z"),
        ], self.score_history_path)

        with self.call("/api/library") as response:
            snapshot = json.load(response)
        summary = snapshot["rows"][0]["score_summary"]
        self.assertEqual(set(summary), {"best", "recent"})
        self.assertEqual(summary["best"]["score"], 950000)
        self.assertEqual(summary["best"]["played_at"], "2025-02-01T00:00:00Z")
        self.assertEqual(summary["recent"]["score"], 820000)
        self.assertEqual(summary["recent"]["played_at"], "2025-03-01T00:00:00Z")

    def test_lyrics_api_saves_reads_and_removes_song_lyrics(self) -> None:
        with self.call("/api/roots", method="POST", value={"path": str(self.root)}, headers={"Content-Type": "application/json"}) as response:
            song_id = json.load(response)["rows"][0]["song_id"]

        lrc_text = "[00:01.20]第一句\n[00:02.50][00:03.00]第二句"
        with self.call("/api/lyrics", method="POST", value={"song_id": song_id, "lrc_text": lrc_text}, headers={"Content-Type": "application/json"}) as response:
            saved = json.load(response)["lyrics"]
        self.assertEqual(saved, {"lrc_text": lrc_text, "offset_ms": 0})

        with self.call(f"/api/lyrics?song_id={quote(song_id)}") as response:
            payload = json.load(response)
        self.assertEqual(payload["lyrics"], saved)
        self.assertEqual(payload["lines"], [
            {"time_ms": 1200, "text": "第一句", "line_id": 0},
            {"time_ms": 2500, "text": "第二句", "line_id": 1},
            {"time_ms": 3000, "text": "第二句", "line_id": 1},
        ])

        with self.call("/api/lyrics", method="POST", value={"song_id": song_id, "offset_ms": -350}, headers={"Content-Type": "application/json"}) as response:
            adjusted = json.load(response)["lyrics"]
        self.assertEqual(adjusted, {"lrc_text": lrc_text, "offset_ms": -350})
        with self.call(f"/api/lyrics?song_id={quote(song_id)}") as response:
            self.assertEqual(json.load(response)["lyrics"], adjusted)

        with self.call("/api/lyrics", method="DELETE", value={"song_id": song_id}, headers={"Content-Type": "application/json"}) as response:
            self.assertIsNone(json.load(response)["lyrics"])
        with self.call(f"/api/lyrics?song_id={quote(song_id)}") as response:
            self.assertIsNone(json.load(response)["lyrics"])

    def test_playlist_api_persists_favorites_and_exact_stepmania_difficulties(self) -> None:
        origin = "http://127.0.0.1:8765"
        with self.call("/api/playlists", method="OPTIONS", headers={"Origin": origin}) as response:
            self.assertEqual(response.status, 204)
            self.assertEqual(response.headers["Access-Control-Allow-Origin"], origin)

        sm = self.root / "steps.sm"
        sm.write_text(
            "#TITLE:练习曲;\n#ARTIST:原创作者;\n#MUSIC:track.wav;\n"
            "#NOTES:\ndance-single:\nMapper:\nEasy:\n1:\n0,0,0,0,0:\n0000\n1000\n;\n"
            "#NOTES:\ndance-single:\nMapper:\nHard:\n1:\n0,0,0,0,0:\n0000\n0100\n;\n",
            encoding="utf-8",
        )
        headers = {"Content-Type": "application/json", "Origin": origin}
        with self.call("/api/roots", method="POST", value={"path": str(self.root)}, headers=headers) as response:
            rows = json.load(response)["rows"]
        sm_rows = [row for row in rows if row["chart_path"] == str(sm)]
        self.assertEqual([row["difficulty"] for row in sm_rows], ["Easy", "Hard"])
        with self.call("/api/favorites", method="POST", value={"song_id": sm_rows[0]["song_id"], "favorite": True}, headers=headers) as response:
            self.assertTrue(json.load(response)["favorite"])
        with self.call("/api/playlists", method="POST", value={"name": "每日练习"}, headers=headers) as response:
            playlist = json.load(response)
        for row in sm_rows:
            with self.call(
                f"/api/playlists/{playlist['id']}/items",
                method="POST",
                value={key: row.get(key) for key in ("song_id", "chart_path", "chart_index", "title", "artist", "difficulty", "format", "audio_path", "audio_exists")},
                headers=headers,
            ):
                pass
        with self.call(f"/api/playlists/{playlist['id']}") as response:
            saved = json.load(response)
        self.assertEqual([item["chart_index"] for item in saved["items"]], [1, 2])
        self.assertEqual([item["audio_path"] for item in saved["items"]], [str(self.audio.resolve()), str(self.audio.resolve())])
        with self.call(f"/api/playlists/{playlist['id']}/items/order", method="PATCH", value={"from_index": 0, "to_index": 1}, headers=headers):
            pass
        with self.call(
            f"/api/playlists/{playlist['id']}/items",
            method="DELETE",
            value={"chart_path": str(sm), "chart_index": 1},
            headers=headers,
        ) as response:
            remaining = json.load(response)["items"]
        self.assertEqual([item["chart_index"] for item in remaining], [2])
        with self.call("/api/playlists/preferences", method="PATCH", value={"auto_advance": True}, headers=headers):
            pass
        restarted = PlaylistStore(self.playlist_path).snapshot()
        self.assertEqual(restarted["favorites"], [sm_rows[0]["song_id"]])
        self.assertTrue(restarted["auto_advance"])
        self.assertEqual(restarted["playlists"][0]["items"][0]["difficulty"], "Hard")


if __name__ == "__main__":
    unittest.main()
