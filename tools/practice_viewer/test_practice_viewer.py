import unittest

from tools.practice_viewer import (
    chart_ms_to_media_seconds,
    media_seconds_to_chart_ms,
    parse_chart_text,
)


class PracticeViewerTests(unittest.TestCase):
    def test_parse_mania_taps_and_holds(self):
        chart = """osu file format v14
[General]
Mode:3
[Difficulty]
CircleSize:4
[HitObjects]
64,192,1000,1,0,0:0:0:0:
192,192,1500,128,0,2400:0:0:0:0:
448,192,3200,1,0,0:0:0:0:
"""

        parsed = parse_chart_text(chart)

        self.assertEqual(parsed["key_count"], 4)
        self.assertEqual(
            [(note["column"], note["start_ms"], note["end_ms"]) for note in parsed["notes"]],
            [(0, 1000, 1000), (1, 1500, 2400), (3, 3200, 3200)],
        )
        self.assertEqual(parsed["audio_offset_ms"], 0)
        seven_key = parse_chart_text(
            "[General]\nMode:3\n[Difficulty]\nCircleSize:7\n"
            "[HitObjects]\n511,192,25,1,0,0:0:0:0:\n"
        )
        self.assertEqual((seven_key["key_count"], seven_key["notes"][0]["column"]), (7, 6))

    def test_chart_and_media_time_conversions_with_signed_offsets(self):
        for offset_ms in (-125, 250):
            chart_ms = 1840
            media_seconds = chart_ms_to_media_seconds(chart_ms, offset_ms)

            self.assertAlmostEqual(media_seconds, (chart_ms + offset_ms) / 1000)
            self.assertEqual(media_seconds_to_chart_ms(media_seconds, offset_ms), chart_ms)


if __name__ == "__main__":
    unittest.main()
