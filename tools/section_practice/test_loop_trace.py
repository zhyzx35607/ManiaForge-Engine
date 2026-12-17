import unittest

from tools.section_practice.loop_trace import select_current_loopbacks


class SectionPracticeLoopTraceTests(unittest.TestCase):
    def test_excludes_matching_loopbacks_from_previous_rounds(self) -> None:
        seeks = [
            {"at": 10.0, "fromMs": 15_600.0, "toMs": 11_250.0, "rate": 1.0},
            {"at": 20.0, "fromMs": 15_600.0, "toMs": 11_250.0, "rate": 0.9},
            {"at": 31.0, "fromMs": 15_600.0, "toMs": 11_250.0, "rate": 0.75},
            {"at": 32.0, "fromMs": 15_600.0, "toMs": 11_250.0, "rate": 0.75},
        ]

        self.assertEqual(select_current_loopbacks(seeks, started_at=30.0), seeks[2:])


if __name__ == "__main__":
    unittest.main()
