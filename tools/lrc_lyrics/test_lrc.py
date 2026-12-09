"""High-signal checks for LRC parsing, lookup, and persistence."""

from __future__ import annotations

import tempfile
import unittest
from pathlib import Path

from tools.lrc_lyrics.parser import current_lyrics, parse_lrc
from tools.lrc_lyrics.store import LyricsStore


class LrcLyricsTest(unittest.TestCase):
    def test_common_tags_metadata_and_multiple_timestamps(self) -> None:
        rows = parse_lrc("\ufeff[ar:原创]\n[offset:-100]\n[00:01.2][00:02.34]第一句\n[00:03.456]第二句")
        self.assertEqual(
            rows,
            [
                {"time_ms": 1100, "text": "第一句", "line_id": 2},
                {"time_ms": 2240, "text": "第一句", "line_id": 2},
                {"time_ms": 3356, "text": "第二句", "line_id": 3},
            ],
        )
        first_cue = current_lyrics(rows, 1500)
        self.assertEqual(first_cue["current"]["text"], "第一句")
        self.assertEqual(first_cue["next"]["text"], "第二句")
        repeated_cue = current_lyrics(rows, 2240)
        self.assertEqual(repeated_cue["current"]["text"], "第一句")
        self.assertEqual(repeated_cue["next"]["text"], "第二句")

    def test_current_and_next_follow_audio_time_and_offset(self) -> None:
        rows = parse_lrc("[00:01.00]第一句\n[00:02.00]第二句")
        before = current_lyrics(rows, 900)
        self.assertIsNone(before["current"])
        self.assertEqual(before["next"]["text"], "第一句")
        shifted = current_lyrics(rows, 1300, offset_ms=200)
        self.assertEqual(shifted["current"]["text"], "第一句")
        self.assertEqual(shifted["next"]["text"], "第二句")
        self.assertIsNone(current_lyrics(rows, 5000)["next"])

    def test_song_lrc_and_offset_survive_reopen_and_can_be_removed(self) -> None:
        with tempfile.TemporaryDirectory() as temporary:
            path = Path(temporary) / "lyrics.json"
            store = LyricsStore(path)
            store.save("song-id", "[00:01.00]第一句")
            store.set_offset("song-id", -180)
            reopened = LyricsStore(path)
            self.assertEqual(
                reopened.get("song-id"),
                {"lrc_text": "[00:01.00]第一句", "offset_ms": -180},
            )
            self.assertTrue(reopened.remove("song-id"))
            self.assertIsNone(reopened.get("song-id"))

    def test_saved_offset_must_be_an_integer_not_a_boolean(self) -> None:
        with tempfile.TemporaryDirectory() as temporary:
            path = Path(temporary) / "lyrics.json"
            path.write_text(
                '{"version":1,"songs":{"song-id":{"lrc_text":"[00:01]词句","offset_ms":true}}}',
                encoding="utf-8",
            )
            with self.assertRaisesRegex(ValueError, "格式无效"):
                LyricsStore(path).get("song-id")


if __name__ == "__main__":
    unittest.main()
