"""Focused setlist persistence smoke tests."""

import tempfile
import unittest
from pathlib import Path

from tools.setlist_builder.setlist_store import get_setlist, save_setlist


ROOT = Path(__file__).resolve().parents[2]
SAMPLE_CHART = ROOT / "tools" / "difficulty_arranger" / "fixtures" / "phrase-chart.osu"
TOOL_DIR = Path(__file__).resolve().parent


class SetlistStoreSmokeTest(unittest.TestCase):
    def test_save_reload_keeps_speed_and_reports_missing_files(self) -> None:
        with tempfile.TemporaryDirectory(prefix=".setlist-smoke-", dir=TOOL_DIR) as data_dir:
            missing_chart = Path(data_dir) / "restored.osu"
            saved = save_setlist(
                {
                    "name": "Smoke Session",
                    "charts": [
                        {"path": str(SAMPLE_CHART), "rate": 0.85},
                        {"path": str(missing_chart), "rate": 1.25},
                    ],
                },
                data_dir,
            )
            self.assertEqual([chart["rate"] for chart in saved["charts"]], [0.85, 1.25])
            self.assertTrue(saved["charts"][1]["missing"])

            missing_chart.write_text("osu file format v14\n", encoding="utf-8")
            reloaded = get_setlist("Smoke Session", data_dir)
            self.assertIsNotNone(reloaded)
            assert reloaded is not None
            self.assertEqual([chart["rate"] for chart in reloaded["charts"]], [0.85, 1.25])
            self.assertFalse(reloaded["charts"][1]["missing"])


if __name__ == "__main__":
    unittest.main()
