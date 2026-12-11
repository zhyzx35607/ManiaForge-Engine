from __future__ import annotations

import json
import multiprocessing
import tempfile
import unittest
from pathlib import Path

from tools.playlists import PlaylistStore


def _create_playlists_concurrently(path: str, worker: int, start: multiprocessing.synchronize.Event) -> None:
    if not start.wait(timeout=20):
        raise TimeoutError("concurrent playlist test was not started")
    store = PlaylistStore(path)
    for index in range(12):
        store.create_playlist(f"worker-{worker}-{index}")


class PlaylistStoreTests(unittest.TestCase):
    def test_favorite_operations_require_a_nonempty_song_id(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            store = PlaylistStore(Path(directory) / "state.json")
            for song_id in (None, 3, "", "   "):
                with self.subTest(song_id=song_id), self.assertRaises(ValueError):
                    store.set_favorite(song_id, True)
                with self.subTest(song_id=song_id), self.assertRaises(ValueError):
                    store.toggle_favorite(song_id)

    def test_favorites_playlist_order_and_preferences_survive_restart(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / "data" / "playlists.json"
            first = PlaylistStore(path)
            self.assertFalse(first.snapshot()["auto_advance"])
            self.assertTrue(first.set_favorite("song-a", True))
            playlist = first.create_playlist("每日练习")
            charts = [
                {"song_id": "song-a", "chart_path": "/charts/a.osu", "audio_path": "/audio/a.wav", "title": "A", "difficulty": "Hard"},
                {"song_id": "song-b", "chart_path": "/charts/b.osu", "audio_path": "/audio/b.wav", "title": "B", "difficulty": "Insane"},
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
            self.assertEqual([item["audio_path"] for item in saved["playlists"][0]["items"]], ["/audio/b.wav", "/audio/a.wav"])

    def test_concurrent_processes_preserve_all_playlist_updates(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            path = str(Path(directory) / "playlists.json")
            context = multiprocessing.get_context("spawn")
            start = context.Event()
            processes = [
                context.Process(target=_create_playlists_concurrently, args=(path, worker, start))
                for worker in range(6)
            ]
            try:
                for process in processes:
                    process.start()
                start.set()
                for process in processes:
                    process.join(timeout=30)
            finally:
                for process in processes:
                    if process.is_alive():
                        process.terminate()
                    process.join()

            self.assertEqual([process.exitcode for process in processes], [0] * len(processes))
            saved = PlaylistStore(path).snapshot()["playlists"]
            saved_names = {playlist["name"] for playlist in saved}
            expected_names = {
                f"worker-{worker}-{index}"
                for worker in range(len(processes))
                for index in range(12)
            }
            self.assertEqual(saved_names, expected_names)

    def test_item_removal_is_by_chart_and_missing_resources_are_reported(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            chart = Path(directory) / "present.osu"
            chart.write_text("chart", encoding="utf-8")
            missing_audio = Path(directory) / "gone.wav"
            missing_chart = Path(directory) / "gone.osu"
            store = PlaylistStore(Path(directory) / "state.json")
            playlist = store.create_playlist("本地曲目")
            store.add_item(playlist["id"], {
                "song_id": "song", "chart_path": str(chart), "audio_path": str(missing_audio), "difficulty": "Normal"
            })
            store.add_item(playlist["id"], {
                "song_id": "song", "chart_path": str(missing_chart), "audio_path": str(missing_audio), "difficulty": "Hard"
            })
            missing = store.missing_items(playlist["id"])
            self.assertEqual([item["missing_resources"] for item in missing], [["音频"], ["谱面", "音频"]])
            result = store.remove_item(playlist["id"], str(chart))
            self.assertEqual([item["difficulty"] for item in result["items"]], ["Hard"])

    def test_older_items_without_audio_path_remain_readable(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            chart = Path(directory) / "older.osu"
            chart.write_text("chart", encoding="utf-8")
            path = Path(directory) / "playlists.json"
            path.write_text(
                '{"version":1,"favorites":[],"playlists":[{"id":"old","name":"旧歌单",'
                f'"items":[{{"song_id":"song","chart_path":{json.dumps(str(chart))},"difficulty":"Normal"}}]}}],'
                '"auto_advance":false}',
                encoding="utf-8",
            )
            store = PlaylistStore(path)
            saved_item = store.snapshot()["playlists"][0]["items"][0]
            self.assertNotIn("audio_path", saved_item)
            self.assertEqual(store.missing_items("old")[0]["missing_resources"], ["音频"])

    def test_add_item_rejects_non_string_paths(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            store = PlaylistStore(Path(directory) / "state.json")
            playlist = store.create_playlist("路径校验")
            item = {"song_id": "song", "chart_path": "/charts/a.osu", "difficulty": "Hard"}
            for invalid_path in (None, 3, Path("/charts/a.osu")):
                with self.subTest(chart_path=invalid_path), self.assertRaises(ValueError):
                    store.add_item(playlist["id"], {**item, "chart_path": invalid_path})
            with self.assertRaises(ValueError):
                store.add_item(playlist["id"], {**item, "audio_path": 3})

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
