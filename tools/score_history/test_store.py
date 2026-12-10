"""成绩历史读写与 HTTP 入口冒烟验证。"""

from __future__ import annotations

import json
import os
import tempfile
import threading
import unittest
from http.server import ThreadingHTTPServer
from urllib.request import Request, urlopen

from tools.score_history.serve import ScoreHistoryHandler
from tools.score_history.store import query_records, save_result


def play(score: int, played_at: str, difficulty: str = "Normal") -> dict:
    return {
        "chart_id": "chart-demo",
        "chart": {"title": "晚风花园", "artist": "示例乐队", "difficulty": difficulty, "keys": 4, "objects": 8, "duration_ms": 12000},
        "played_at": played_at,
        "player": {"score": score, "accuracy": 0.97, "combo": 8},
    }


class ScoreHistoryTests(unittest.TestCase):
    def test_saves_filters_and_summarizes_scores(self) -> None:
        with tempfile.TemporaryDirectory() as temporary:
            path = os.path.join(temporary, "scores.json")
            save_result(play(1000, "2026-12-01T10:00:00Z"), path)
            save_result(play(1200, "2026-12-02T10:00:00Z"), path)
            save_result(play(1800, "2026-12-02T11:00:00Z", "Hard"), path)

            result = query_records(path=path, song="晚风", difficulty="Normal", date_from="2026-12-02")

            self.assertEqual(len(result["records"]), 1)
            self.assertEqual(result["best"]["score"], 1200)
            self.assertEqual(result["recent"]["played_at"], "2026-12-02T10:00:00Z")
            self.assertEqual(result["trend"][0]["combo"], 8)
            self.assertEqual(result["records"][0]["song_id"], "31b39505f839b585")

    def test_http_settlement_is_visible_after_a_new_history_request(self) -> None:
        with tempfile.TemporaryDirectory() as temporary:
            previous = os.environ.get("MANIAFORGE_SCORE_HISTORY_FILE")
            os.environ["MANIAFORGE_SCORE_HISTORY_FILE"] = os.path.join(temporary, "scores.json")
            server = ThreadingHTTPServer(("127.0.0.1", 0), ScoreHistoryHandler)
            worker = threading.Thread(target=server.serve_forever, daemon=True)
            worker.start()
            try:
                base = f"http://127.0.0.1:{server.server_port}"
                result = play(2400, "2026-12-10T12:30:00Z")
                result["song_id"] = "library-song-id"
                request = Request(f"{base}/api/results", data=json.dumps({"play": result}).encode(), headers={"Content-Type": "application/json"}, method="POST")
                with urlopen(request) as response:
                    self.assertEqual(response.status, 201)
                with urlopen(f"{base}/api/history?song_id=library-song-id&difficulty=Normal") as response:
                    payload = json.load(response)
                with urlopen(f"{base}/api/summary?chart_id=chart-demo&difficulty=Normal") as response:
                    summary = json.load(response)
                self.assertEqual(payload["records"][0]["score"], 2400)
                self.assertEqual(payload["records"][0]["song_id"], "library-song-id")
                self.assertEqual(summary["best"]["score"], 2400)
                self.assertEqual(summary["recent"]["played_at"], "2026-12-10T12:30:00Z")
            finally:
                server.shutdown()
                server.server_close()
                worker.join(timeout=2)
                if previous is None:
                    os.environ.pop("MANIAFORGE_SCORE_HISTORY_FILE", None)
                else:
                    os.environ["MANIAFORGE_SCORE_HISTORY_FILE"] = previous


if __name__ == "__main__":
    unittest.main()
