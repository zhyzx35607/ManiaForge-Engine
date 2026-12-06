"""设置模块冒烟测试：默认值、原子持久化和无效数值。"""

import json
import os
import tempfile
import unittest
from pathlib import Path

from tools.input_calibration.settings import read_preferences, write_preferences


class PreferencesSmokeTest(unittest.TestCase):
    def setUp(self):
        self.directory = tempfile.TemporaryDirectory(dir=Path(__file__).resolve().parent)
        self.settings = Path(self.directory.name) / "settings.json"
        self.previous_path = os.environ.get("MANIAFORGE_SETTINGS_PATH")
        os.environ["MANIAFORGE_SETTINGS_PATH"] = str(self.settings)

    def tearDown(self):
        if self.previous_path is None:
            os.environ.pop("MANIAFORGE_SETTINGS_PATH", None)
        else:
            os.environ["MANIAFORGE_SETTINGS_PATH"] = self.previous_path
        self.directory.cleanup()

    def test_missing_file_defaults_to_zero_and_saved_value_survives_read(self):
        self.assertEqual(read_preferences()["timing_offset_ms"], 0.0)
        write_preferences({"schema_version": 1, "timing_offset_ms": -12.5, "previous_timing_offset_ms": 0.0})
        self.assertEqual(read_preferences()["timing_offset_ms"], -12.5)
        self.assertFalse(list(self.settings.parent.glob("settings-*.tmp")))

    def test_non_finite_offset_is_rejected(self):
        self.settings.write_text(json.dumps({"timing_offset_ms": float("inf")}), encoding="utf-8")
        with self.assertRaises(ValueError):
            read_preferences()


if __name__ == "__main__":
    unittest.main()
