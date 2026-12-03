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
CHART = ROOT / "crates" / "mania-chart-convert" / "fixtures" / "synthetic.json"
BEAT_GRID = ROOT / "tools" / "difficulty_lab" / "fixtures" / "synthetic.beatgrid.json"
EXAMPLES = ROOT / "tools" / "difficulty_lab" / "examples"
OSU_CHART = ROOT / "crates" / "mania-patterns" / "fixtures" / "jacks.osu"


class _ScorecardHtml(HTMLParser):
    def __init__(self):
        super().__init__()
        self.capturing_payload = False
        self.payload_parts = []
        self.summary = {}
        self.peak_items = []
        self.highlighted_peaks = []
        self.summary_field = None
        self.summary_text = []

    def handle_starttag(self, tag, attrs):
        attributes = dict(attrs)
        if tag == "script" and attributes.get("id") == "scorecard-data":
            self.capturing_payload = True
        elif tag == "strong" and "data-summary-field" in attributes:
            self.summary_field = attributes["data-summary-field"]
            self.summary[self.summary_field] = {
                "value": json.loads(attributes["data-value"]),
                "text": "",
            }
            self.summary_text = []
        elif tag == "li" and "data-peak-id" in attributes:
            self.peak_items.append(
                {
                    "id": attributes["data-peak-id"],
                    "score": json.loads(attributes["data-peak-score"]),
                    "event_indices": json.loads(attributes["data-event-indices"]),
                }
            )
        elif tag == "rect" and "peak" in attributes.get("class", "").split():
            self.highlighted_peaks.append(json.loads(attributes["data-peak-details"]))

    def handle_endtag(self, tag):
        if tag == "script" and self.capturing_payload:
            self.capturing_payload = False
        elif tag == "strong" and self.summary_field is not None:
            self.summary[self.summary_field]["text"] = "".join(self.summary_text)
            self.summary_field = None

    def handle_data(self, data):
        if self.capturing_payload:
            self.payload_parts.append(data)
        if self.summary_field is not None:
            self.summary_text.append(data)


class DifficultyCliSmokeTest(unittest.TestCase):
    def test_osu_chart_input_is_normalized(self):
        result = subprocess.run(
            [sys.executable, str(CLI), str(OSU_CHART), "--format", "json"],
            cwd=ROOT,
            check=True,
            capture_output=True,
            text=True,
        )
        report = json.loads(result.stdout)
        self.assertEqual(report["chart"]["keys"], 4)
        self.assertEqual(report["chart"]["event_count"], 5)

    def test_cli_outputs_and_html_highlights_match_the_json_scorecard(self):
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
            for suffix, path in generated.items():
                self.assertEqual(path.read_bytes(), (EXAMPLES / f"synthetic{suffix}").read_bytes())

            report = json.loads(generated[".json"].read_text(encoding="utf-8"))
            html = generated[".html"].read_text(encoding="utf-8")
            html_parser = _ScorecardHtml()
            html_parser.feed(html)
            self.assertTrue(html_parser.payload_parts, "HTML should embed its report as scorecard-data")
            self.assertEqual(json.loads("".join(html_parser.payload_parts)), report)

            self.assertEqual(
                html_parser.summary,
                {
                    "overall_level": {
                        "value": report["summary"]["overall_level"],
                        "text": report["summary"]["overall_level"],
                    },
                    "overall_rating": {
                        "value": report["summary"]["overall_rating"],
                        "text": f'{report["summary"]["overall_rating"]:.2f}',
                    },
                },
            )
            expected_peaks = [
                {
                    "id": peak["skill"],
                    "score": peak["score"],
                    "event_indices": peak["event_indices"],
                }
                for peak in report["peaks"]
            ]
            self.assertEqual(html_parser.peak_items, expected_peaks)

            expected_highlights = []
            for section in report["sections"]:
                section_peaks = [
                    peak
                    for peak in report["peaks"]
                    if peak["start_ms"] == section["start_ms"]
                    and peak["end_ms"] == section["end_ms"]
                ]
                if section_peaks:
                    expected_highlights.append(
                        [
                            {
                                "id": peak["skill"],
                                "score": peak["score"],
                                "event_indices": peak["event_indices"],
                            }
                            for peak in section_peaks
                        ]
                    )
            self.assertEqual(html_parser.highlighted_peaks, expected_highlights)
            self.assertIn("<style>", html)
            self.assertIn("<svg ", html)
            self.assertNotIn("<link ", html)


if __name__ == "__main__":
    unittest.main()
