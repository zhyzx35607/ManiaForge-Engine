import unittest

from tools.personal_records.store import SCORE_MODE, best_score, normalize_play


def play(score: int, score_mode: str = SCORE_MODE, practice: bool | None = None) -> dict:
    result = {
        "chart_id": "shared-chart",
        "chart": {"title": "Sample", "keys": 4, "objects": 12, "duration_ms": 8000},
        "rate": 0.75,
        "score_mode": score_mode,
        "player": {"score": score, "accuracy": 0.9, "combo": 8},
    }
    if practice is not None:
        result["practice"] = practice
    return result


class PracticeRecordTests(unittest.TestCase):
    def test_legacy_practice_records_and_normal_scores_keep_separate_bests(self) -> None:
        legacy = normalize_play(play(900))
        normal = normalize_play(play(500, "normal-score-v1"))
        slow_practice = normalize_play(play(700, SCORE_MODE, True))

        self.assertTrue(legacy["practice"])
        self.assertFalse(normal["practice"])
        records = [legacy, normal, slow_practice]
        self.assertEqual(best_score(records, play(100))["score"], 900)
        self.assertEqual(best_score(records, play(100, "normal-score-v1"))["score"], 500)


if __name__ == "__main__":
    unittest.main()
