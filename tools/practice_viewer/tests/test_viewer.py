from __future__ import annotations

import json
import tempfile
import threading
import unittest
from http.server import ThreadingHTTPServer
from pathlib import Path
from urllib.error import HTTPError
from urllib.request import Request, urlopen

from tools.practice_viewer.reader import read_chart
from tools.practice_viewer.server import make_handler


ROOT = Path(__file__).resolve().parents[1]


class PracticeViewerSmokeTest(unittest.TestCase):
    def test_reads_4k_fixture_with_taps_and_holds(self) -> None:
        chart = read_chart(ROOT / "fixtures" / "looping-daydream.osu")
        self.assertEqual(chart["keys"], 4)
        self.assertEqual(len(chart["objects"]), 15)
        self.assertEqual(sum(note["is_hold"] for note in chart["objects"]), 3)
        self.assertEqual(chart["objects"][2]["end_time_ms"], 1800)

    def test_reads_7k_columns_and_preserves_absolute_times(self) -> None:
        source = """osu file format v14
[General]
Mode: 3
[Difficulty]
CircleSize: 7
[HitObjects]
0,192,1250,1,0,0:0:0:0:
511,192,2000,128,0,2750:0:0:0:0
"""
        with tempfile.TemporaryDirectory(dir=ROOT) as directory:
            path = Path(directory) / "seven.osu"
            path.write_text(source, encoding="utf-8")
            chart = read_chart(path)

        self.assertEqual(chart["keys"], 7)
        self.assertEqual([note["column"] for note in chart["objects"]], [0, 6])
        self.assertEqual([note["time_ms"] for note in chart["objects"]], [1250, 2000])
        self.assertEqual(chart["objects"][1]["end_time_ms"], 2750)

    def test_local_server_serves_chart_audio_range_and_only_known_routes(self) -> None:
        chart = read_chart(ROOT / "fixtures" / "looping-daydream.osu")
        audio_path = ROOT / "fixtures" / "looping-daydream.wav"
        server = ThreadingHTTPServer(("127.0.0.1", 0), make_handler(chart, audio_path))
        worker = threading.Thread(target=server.serve_forever, daemon=True)
        worker.start()
        base = f"http://127.0.0.1:{server.server_port}"
        try:
            with urlopen(f"{base}/") as response:
                self.assertIn("Practice Viewer", response.read().decode())
            with urlopen(f"{base}/api/chart") as response:
                payload = json.load(response)
            self.assertEqual(payload["chart"]["keys"], 4)
            self.assertEqual(payload["audio_url"], "/audio")

            request = Request(f"{base}/audio", headers={"Range": "bytes=0-15"})
            with urlopen(request) as response:
                self.assertEqual(response.status, 206)
                self.assertEqual(len(response.read()), 16)

            with self.assertRaises(HTTPError) as missing:
                urlopen(f"{base}/reader.py")
            self.assertEqual(missing.exception.code, 404)
        finally:
            server.shutdown()
            server.server_close()
            worker.join(timeout=2)


if __name__ == "__main__":
    unittest.main()
