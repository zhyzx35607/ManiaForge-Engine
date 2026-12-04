from __future__ import annotations

import json
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

from tools.song_library.index import scan_root


REPO_ROOT = Path(__file__).resolve().parents[2]


def osu(version: str, audio: str = "track.wav") -> str:
    return f"""osu file format v14

[General]
AudioFilename: {audio}
Mode: 3

[Metadata]
Title:Paper Lanterns
Artist:Factory
Creator:Mapper
Version:{version}

[Difficulty]
CircleSize:4

[HitObjects]
64,192,1000,1,0
"""


class SongLibraryIndexTests(unittest.TestCase):
    def test_groups_difficulties_and_rescan_tracks_moved_chart_and_audio(self) -> None:
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp) / "songs"
            root.mkdir()
            easy = root / "Paper Lanterns [Easy].osu"
            hard = root / "Paper Lanterns [Hard].osu"
            easy.write_text(osu("Easy"), encoding="utf-8")
            hard.write_text(osu("Hard"), encoding="utf-8")

            initial = scan_root(root)
            self.assertEqual({row["difficulty"] for row in initial}, {"Easy", "Hard"})
            self.assertEqual(len({row["song_id"] for row in initial}), 1)
            self.assertTrue(all(row["keys"] == 4 for row in initial))
            self.assertTrue(any("Missing audio:" in notice for row in initial for notice in row["warnings"]))
            self.assertTrue(all(Path(row["chart_path"]).is_file() for row in initial))

            result = subprocess.run(
                [sys.executable, "-m", "tools.song_library.cli", "scan", str(root)],
                cwd=REPO_ROOT,
                capture_output=True,
                text=True,
                check=True,
            )
            self.assertIn("Paper Lanterns — Factory", result.stdout)
            self.assertIn("Easy · 4K · Mapper", result.stdout)
            self.assertIn("Hard · 4K · Mapper", result.stdout)
            self.assertEqual(result.stdout.count("Paper Lanterns — Factory"), 1)

            (root / "track.wav").write_bytes(b"RIFF")
            moved = root / "renamed-hard.osu"
            hard.rename(moved)
            rescanned = scan_root(root)
            hard_row = next(row for row in rescanned if row["difficulty"] == "Hard")
            self.assertEqual(hard_row["chart_path"], str(moved.resolve()))
            self.assertTrue(hard_row["audio_exists"])
            self.assertEqual(hard_row["audio_path"], str((root / "track.wav").resolve()))
            self.assertEqual(len(rescanned), 2)

    def test_unreadable_chart_is_reported_and_cli_prints_notice(self) -> None:
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp)
            broken = root / "broken.osu"
            broken.write_text("not a Mania chart\n", encoding="utf-8")
            rows = scan_root(root)
            self.assertEqual(len(rows), 1)
            self.assertTrue(any("Unreadable chart:" in notice for notice in rows[0]["warnings"]))

            result = subprocess.run(
                [sys.executable, "-m", "tools.song_library.cli", "scan", str(root)],
                cwd=REPO_ROOT,
                capture_output=True,
                text=True,
                check=True,
            )
            self.assertIn("Notice: Unreadable chart:", result.stdout)
            self.assertIn("Notice: No audio filename", result.stdout)

    def test_fractional_key_count_is_reported_as_unreadable(self) -> None:
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp)
            chart = root / "fractional-keys.osu"
            chart.write_text(osu("Malformed").replace("CircleSize:4", "CircleSize:4.5"), encoding="utf-8")
            row = scan_root(root)[0]
            self.assertIsNone(row["keys"])
            self.assertTrue(any("CircleSize must be between 1 and 18" in notice for notice in row["warnings"]))

    def test_supported_stepmania_and_canonical_json_metadata(self) -> None:
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp)
            sm = root / "song.sm"
            sm.write_text(
                "#TITLE:Lantern Steps;\n#ARTIST:Factory;\n#MUSIC:music.ogg;\n#NOTES:dance-single:\nMapper:\nHard:\n5:\n0,0,0,0,0:\n0000\n1000\n;\n",
                encoding="utf-8",
            )
            chart_json = root / "json-chart.json"
            chart_json.write_text(
                json.dumps(
                    {
                        "schema_version": 1,
                        "keys": 5,
                        "metadata": {"title": "JSON Garden", "artist": "Factory", "creator": "Mapper", "version": "5K"},
                        "hit_objects": [{"column": 0}],
                    }
                ),
                encoding="utf-8",
            )
            replay_json = root / "local-replay.json"
            replay_json.write_text(
                json.dumps({"schema_version": 1, "keys": 4, "events": [{"time_ms": 0, "column": 0}]}),
                encoding="utf-8",
            )
            rows = scan_root(root)
            self.assertEqual({row["format"] for row in rows}, {"sm", "json"})
            self.assertEqual(len(rows), 2)
            self.assertEqual(next(row for row in rows if row["format"] == "sm")["difficulty"], "Hard")
            self.assertEqual(next(row for row in rows if row["format"] == "json")["keys"], 5)


if __name__ == "__main__":
    unittest.main()
