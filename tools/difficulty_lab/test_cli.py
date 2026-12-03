"""End-to-end smoke test for the difficulty scorecard CLI."""

import json
from html.parser import HTMLParser
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest


ROOT = Path(__file__).resolve().parents[2]
CLI = ROOT / "tools" / "difficulty_lab" / "cli.py"
CHART = ROOT / "crates" / "mania-patterns" / "fixtures" / "jacks.osu"
SKILLS = ("stream", "jump", "chord", "stamina", "density")


class _ScorecardPayload(HTMLParser):
    def __init__(self):
        super().__init__()
        self.capture = False
        self.parts = []

    def handle_starttag(self, tag, attrs):
        self.capture = dict(attrs).get("id") == "scorecard-data"

    def handle_endtag(self, tag):
        if self.capture:
            self.capture = False

    def handle_data(self, data):
        if self.capture:
            self.parts.append(data)


class DifficultyCliSmokeTest(unittest.TestCase):
    def test_html_embeds_the_json_report_and_highlights_its_peaks(self):
        test_temp_root = ROOT / "target" / "difficulty-lab-tests"
        test_temp_root.mkdir(parents=True, exist_ok=True)
        with tempfile.TemporaryDirectory(dir=test_temp_root) as temporary_directory:
            directory = Path(temporary_directory)
            output_base = directory / "scorecard"
            subprocess.run(
                [
                    sys.executable,
                    str(CLI),
                    str(CHART),
                    "--format",
                    "all",
                    "--output",
                    str(output_base),
                    "--profile",
                    "stream_focus",
                ],
                cwd=ROOT,
                check=True,
                capture_output=True,
                text=True,
            )

            report = json.loads(output_base.with_suffix(".json").read_text(encoding="utf-8"))
            html = output_base.with_suffix(".html").read_text(encoding="utf-8")
            markdown = output_base.with_suffix(".md").read_text(encoding="utf-8")
            payload_parser = _ScorecardPayload()
            payload_parser.feed(html)
            self.assertTrue(payload_parser.parts, "HTML should embed its report as scorecard-data")
            embedded_report = json.loads("".join(payload_parser.parts))

            self.assertEqual(embedded_report, report)
            self.assertEqual(set(report["skills"]), set(SKILLS))
            profile_name = report["profile"]["name"].lower().replace(" ", "_")
            self.assertIn("stream", profile_name)
            self.assertEqual(report["chart"]["keys"], 4)
            self.assertIn("4 keys", html)
            self.assertTrue(report["summary"]["overall_level"])
            self.assertGreater(report["summary"]["overall_rating"], 0)
            self.assertEqual(report["skills"]["stream"]["peak"]["event_indices"], [0, 1, 2, 3])
            self.assertEqual(report["skills"]["jump"]["peak"]["event_indices"], [4])
            self.assertIn(report["summary"]["overall_level"], markdown)
            self.assertIn(f'{report["summary"]["overall_rating"]:.2f}', markdown)
            self.assertIn("Timing assumptions", markdown)
            self.assertIn("Stream", markdown)

            skill_peak_ranges = {
                (skill["peak"]["start_ms"], skill["peak"]["end_ms"])
                for skill in report["skills"].values()
                if skill.get("peak") and skill["score"] > 0
            }
            report_peak_ranges = {
                (peak["start_ms"], peak["end_ms"]) for peak in report["peaks"]
            }
            self.assertTrue(skill_peak_ranges)
            self.assertTrue(skill_peak_ranges.issubset(report_peak_ranges))
            self.assertEqual(html.count('class="strain-bar peak"'), len(report_peak_ranges))


if __name__ == "__main__":
    unittest.main()
