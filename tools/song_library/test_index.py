from __future__ import annotations

import json
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

from tools.song_library.index import scan_root
from tools.song_library.store import LibraryStore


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
    def test_default_library_discovers_bundled_songs_until_roots_are_saved(self) -> None:
        with tempfile.TemporaryDirectory() as temp:
            store_path = Path(temp) / "song-library.json"
            with patch.dict("os.environ", {"MANIAFORGE_SONG_LIBRARY_FILE": str(store_path)}):
                snapshot = LibraryStore().snapshot()
                self.assertEqual(
                    {row["title"] for row in snapshot["rows"]},
                    {"Loop Study", "Paper Satellites"},
                )
                self.assertTrue(all(row["audio_exists"] for row in snapshot["rows"]))
                self.assertEqual(
                    snapshot["roots"],
                    [{"path": str((REPO_ROOT / "tools/song_library/fixtures").resolve()), "exists": True}],
                )
                self.assertEqual(
                    {row["overall_difficulty"] for row in snapshot["rows"]},
                    {3.0, 6.0},
                )

                self.assertEqual(LibraryStore(store_path).snapshot()["roots"], [])
                store_path.write_text('{"version": 1, "roots": []}\n', encoding="utf-8")
                self.assertEqual(LibraryStore().snapshot(), {"roots": [], "rows": []})

    def test_groups_difficulties_and_rescan_tracks_moved_chart_and_audio(self) -> None:
        with tempfile.TemporaryDirectory() as temp:
            base = Path(temp)
            root = base / "songs"
            root.mkdir()
            easy = root / "Paper Lanterns [Easy].osu"
            hard = root / "Paper Lanterns [Hard].osu"
            easy.write_text(osu("Easy"), encoding="utf-8")
            hard.write_text(osu("Hard"), encoding="utf-8")
            other_root = base / "other-songs"
            other_root.mkdir()
            (other_root / "Amber Sky.osu").write_text(
                osu("Expert").replace("Paper Lanterns", "Amber Sky"), encoding="utf-8"
            )
            store_path = base / "settings" / "song-library.json"

            initial = scan_root(root)
            self.assertEqual({row["difficulty"] for row in initial}, {"Easy", "Hard"})
            self.assertEqual(len({row["song_id"] for row in initial}), 1)
            self.assertTrue(all(row["keys"] == 4 for row in initial))
            self.assertTrue(any("Missing audio:" in notice for row in initial for notice in row["warnings"]))
            self.assertTrue(all(Path(row["chart_path"]).is_file() for row in initial))

            result = subprocess.run(
                [
                    sys.executable,
                    "-m",
                    "tools.song_library.cli",
                    "scan",
                    str(root),
                    str(other_root),
                    "--store",
                    str(store_path),
                ],
                cwd=REPO_ROOT,
                capture_output=True,
                text=True,
                check=True,
            )
            self.assertIn("Paper Lanterns — Factory", result.stdout)
            self.assertIn("Amber Sky — Factory", result.stdout)
            self.assertIn("Easy · 4K · 谱师：Mapper", result.stdout)
            self.assertIn("Hard · 4K · 谱师：Mapper", result.stdout)
            self.assertEqual(result.stdout.count("Paper Lanterns — Factory"), 1)
            self.assertEqual(
                json.loads(store_path.read_text(encoding="utf-8"))["roots"],
                [str(root.resolve()), str(other_root.resolve())],
            )

            (root / "track.wav").write_bytes(b"RIFF")
            moved = root / "renamed-hard.osu"
            hard.rename(moved)
            rescanned = scan_root(root)
            hard_row = next(row for row in rescanned if row["difficulty"] == "Hard")
            self.assertEqual(hard_row["chart_path"], str(moved.resolve()))
            self.assertTrue(hard_row["audio_exists"])
            self.assertEqual(hard_row["audio_path"], str((root / "track.wav").resolve()))
            self.assertEqual(len(rescanned), 2)

            cli_rescan = subprocess.run(
                [
                    sys.executable,
                    "-m",
                    "tools.song_library.cli",
                    "scan",
                    "--rescan",
                    "--store",
                    str(store_path),
                    "--json",
                ],
                cwd=REPO_ROOT,
                capture_output=True,
                text=True,
                check=True,
            )
            saved_rows = json.loads(cli_rescan.stdout)
            saved_hard = next(row for row in saved_rows if row["difficulty"] == "Hard")
            self.assertEqual(len(saved_rows), 3)
            self.assertEqual(saved_hard["chart_path"], str(moved.resolve()))
            self.assertTrue(saved_hard["audio_exists"])

    def test_cli_indexes_bundled_sample_chart_folder(self) -> None:
        sample_root = Path(__file__).resolve().parent / "fixtures" / "paper-satellites"
        with tempfile.TemporaryDirectory() as temp:
            result = subprocess.run(
                [
                    sys.executable,
                    "-m",
                    "tools.song_library.cli",
                    "scan",
                    str(sample_root),
                    "--store",
                    str(Path(temp) / "settings.json"),
                    "--json",
                ],
                cwd=REPO_ROOT,
                capture_output=True,
                text=True,
                check=True,
            )

        rows = json.loads(result.stdout)
        self.assertEqual({row["title"] for row in rows}, {"Paper Satellites"})
        self.assertEqual({row["difficulty"] for row in rows}, {"Afterglow", "Daybreak"})
        self.assertTrue(all(row["audio_exists"] for row in rows))

    def test_unreadable_chart_is_reported_and_cli_prints_notice(self) -> None:
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp)
            broken = root / "broken.osu"
            broken.write_text("not a Mania chart\n", encoding="utf-8")
            rows = scan_root(root)
            self.assertEqual(len(rows), 1)
            self.assertTrue(any("Unreadable chart:" in notice for notice in rows[0]["warnings"]))

            result = subprocess.run(
                [
                    sys.executable,
                    "-m",
                    "tools.song_library.cli",
                    "scan",
                    str(root),
                    "--store",
                    str(root.parent / "settings.json"),
                ],
                cwd=REPO_ROOT,
                capture_output=True,
                text=True,
                check=True,
            )
            self.assertIn("提示：Unreadable chart:", result.stdout)
            self.assertIn("提示：No audio filename", result.stdout)

    def test_fractional_key_count_is_reported_as_unreadable(self) -> None:
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp)
            chart = root / "fractional-keys.osu"
            chart.write_text(osu("Malformed").replace("CircleSize:4", "CircleSize:4.5"), encoding="utf-8")
            row = scan_root(root)[0]
            self.assertIsNone(row["keys"])
            self.assertTrue(any("CircleSize must be between 1 and 18" in notice for notice in row["warnings"]))

    def test_osu_overall_difficulty_is_indexed_and_invalid_values_stay_unknown(self) -> None:
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp)
            (root / "rated.osu").write_text(
                osu("Rated").replace("CircleSize:4", "CircleSize:4\nOverallDifficulty:7.5"),
                encoding="utf-8",
            )
            (root / "unrated.osu").write_text(osu("Unrated"), encoding="utf-8")
            (root / "invalid.osu").write_text(
                osu("Invalid").replace("CircleSize:4", "CircleSize:4\nOverallDifficulty:NaN"),
                encoding="utf-8",
            )

            rows = {row["difficulty"]: row for row in scan_root(root)}

            self.assertEqual(rows["Rated"]["overall_difficulty"], 7.5)
            self.assertIsNone(rows["Unrated"]["overall_difficulty"])
            self.assertIsNone(rows["Invalid"]["overall_difficulty"])

    def test_optional_preview_start_metadata_is_indexed_in_milliseconds(self) -> None:
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp)
            (root / "explicit.osu").write_text(
                osu("Explicit").replace("[General]", "[General]\nPreviewTime:5000"), encoding="utf-8"
            )
            (root / "unspecified.osu").write_text(
                osu("Unspecified").replace("[General]", "[General]\nPreviewTime:-1"), encoding="utf-8"
            )
            (root / "song.sm").write_text(
                "#TITLE:Lantern Steps;\n#MUSIC:music.ogg;\n#SAMPLESTART:1.75;\n"
                "#NOTES:dance-single:\nMapper:\nHard:\n5:\n0,0,0,0,0:\n0000\n1000\n;\n",
                encoding="utf-8",
            )

            rows = {Path(row["chart_path"]).name: row for row in scan_root(root)}

            self.assertEqual(rows["explicit.osu"]["preview_time_ms"], 5000)
            self.assertIsNone(rows["unspecified.osu"]["preview_time_ms"])
            self.assertEqual(rows["song.sm"]["preview_time_ms"], 1750)

    def test_supported_stepmania_and_canonical_json_metadata(self) -> None:
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp)
            sm = root / "song.sm"
            sm.write_text(
                "#TITLE:Lantern Steps;\n#ARTIST:Factory;\n#MUSIC:music.ogg;\n"
                "#NOTES:dance-single:\nMapper:\nHard:\n5:\n0,0,0,0,0:\n0000\n1000\n;\n"
                "#NOTES:dance-single:\nMapper:\nChallenge:\n8:\n0,0,0,0,0:\n0000\n0010\n;\n",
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
            self.assertEqual(len(rows), 3)
            sm_rows = [row for row in rows if row["format"] == "sm"]
            self.assertEqual([row["difficulty"] for row in sm_rows], ["Hard", "Challenge"])
            self.assertEqual([row["chart_index"] for row in sm_rows], [1, 2])
            self.assertEqual(next(row for row in rows if row["format"] == "json")["keys"], 5)

    def test_library_store_rescans_missing_roots_and_removes_roots_without_deleting_files(self) -> None:
        with tempfile.TemporaryDirectory() as temp:
            base = Path(temp)
            root = base / "collection"
            root.mkdir()
            chart = root / "Paper Lanterns [Easy].osu"
            audio = root / "track.wav"
            chart.write_text(osu("Easy"), encoding="utf-8")
            audio.write_bytes(b"RIFF")
            other_root = base / "other-collection"
            other_root.mkdir()
            other_chart = other_root / "other.osu"
            other_chart.write_text(osu("Hard"), encoding="utf-8")
            store = LibraryStore(base / "config" / "roots.json")

            store.add_root(root)
            added = store.add_root(other_root)
            self.assertEqual(len(added["roots"]), 2)
            self.assertEqual(len(added["rows"]), 2)
            self.assertTrue(next(row for row in added["rows"] if row["chart_path"] == str(chart.resolve()))["audio_exists"])

            moved = base / "moved-collection"
            root.rename(moved)
            rescanned = store.rescan()
            self.assertEqual(rescanned["roots"], [
                {"path": str(root.resolve()), "exists": False},
                {"path": str(other_root.resolve()), "exists": True},
            ])
            self.assertEqual([row["chart_path"] for row in rescanned["rows"]], [str(other_chart.resolve())])
            self.assertFalse(chart.exists())
            self.assertTrue((moved / chart.name).is_file())
            self.assertTrue((moved / audio.name).is_file())

            removed = store.remove_root(root)
            self.assertEqual(removed["roots"], [{"path": str(other_root.resolve()), "exists": True}])
            self.assertEqual([row["chart_path"] for row in removed["rows"]], [str(other_chart.resolve())])
            self.assertTrue((moved / chart.name).is_file())
            self.assertTrue((moved / audio.name).is_file())


if __name__ == "__main__":
    unittest.main()
