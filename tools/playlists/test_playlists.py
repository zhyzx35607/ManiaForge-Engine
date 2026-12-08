from __future__ import annotations

import tempfile
import unittest
from pathlib import Path

from tools.playlists import PlaylistStore


class PlaylistStoreTests(unittest.TestCase):
    def test_favorites_playlist_order_and_preferences_survive_restart(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / "data" / "playlists.json"
            first = PlaylistStore(path)
            self.assertFalse(first.snapshot()["auto_advance"])
            self.assertTrue(first.set_favorite("song-a", True))
            playlist = first.create_playlist("每日练习")
            charts = [
                {"song_id": "song-a", "chart_path": "/charts/a.osu", "title": "A", "difficulty": "Hard"},
                {"song_id": "song-b", "chart_path": "/charts/b.osu", "title": "B", "difficulty": "Insane"},
            ]
            first.add_item(playlist["id"], charts[0])
            first.add_item(playlist["id"], charts[1])
            first.move_item(playlist["id"], 0, 1)
            first.rename_playlist(playlist["id"], "热身歌单")
            first.set_auto_advance(True)

            reopened = PlaylistStore(path)
            saved = reopened.snapshot()
            self.assertEqual(saved["favorites"], ["song-a"])
            self.assertTrue(saved["auto_advance"])
            self.assertEqual(saved["playlists"][0]["name"], "热身歌单")
            self.assertEqual([item["difficulty"] for item in saved["playlists"][0]["items"]], ["Insane", "Hard"])
            self.assertEqual([item["chart_path"] for item in saved["playlists"][0]["items"]], ["/charts/b.osu", "/charts/a.osu"])

    def test_item_removal_is_by_chart_and_missing_items_are_reported(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            chart = Path(directory) / "present.osu"
            chart.write_text("chart", encoding="utf-8")
            store = PlaylistStore(Path(directory) / "state.json")
            playlist = store.create_playlist("本地曲目")
            store.add_item(playlist["id"], {"song_id": "song", "chart_path": str(chart), "difficulty": "Normal"})
            store.add_item(playlist["id"], {"song_id": "song", "chart_path": str(Path(directory) / "gone.osu"), "difficulty": "Hard"})
            self.assertEqual(len(store.missing_items(playlist["id"])), 1)
            result = store.remove_item(playlist["id"], str(chart))
            self.assertEqual([item["difficulty"] for item in result["items"]], ["Hard"])

    def test_stepmania_difficulties_share_path_but_keep_distinct_indexes(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            chart = Path(directory) / "song.sm"
            chart.write_text("#NOTES:;", encoding="utf-8")
            store = PlaylistStore(Path(directory) / "state.json")
            playlist = store.create_playlist("StepMania")
            easy = {"song_id": "song", "chart_path": str(chart), "difficulty": "Easy", "chart_index": 1}
            hard = {"song_id": "song", "chart_path": str(chart), "difficulty": "Hard", "chart_index": 2}
            for invalid_index in (0, -1):
                with self.assertRaises(ValueError):
                    store.add_item(playlist["id"], {**easy, "chart_index": invalid_index})
            store.add_item(playlist["id"], easy)
            store.add_item(playlist["id"], hard)
            store.add_item(playlist["id"], hard)

            saved = PlaylistStore(Path(directory) / "state.json").snapshot()["playlists"][0]["items"]
            self.assertEqual([(item["difficulty"], item["chart_index"]) for item in saved], [("Easy", 1), ("Hard", 2)])
            with self.assertRaises(ValueError):
                store.remove_item(playlist["id"], str(chart), 0)
            result = store.remove_item(playlist["id"], str(chart), 1)
            self.assertEqual([(item["difficulty"], item["chart_index"]) for item in result["items"]], [("Hard", 2)])


if __name__ == "__main__":
    unittest.main()
