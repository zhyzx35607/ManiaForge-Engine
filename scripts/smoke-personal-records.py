#!/usr/bin/env python3
"""Exercise two finished Ghost Race runs through the local records dashboard."""

from __future__ import annotations

import json
import os
import re
import subprocess
import sys
import tempfile
from pathlib import Path
from urllib.request import urlopen


ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT))


def start_server(script: Path, env: dict[str, str]) -> tuple[subprocess.Popen[str], str]:
    process = subprocess.Popen(
        [sys.executable, "-u", str(script), "--host", "127.0.0.1", "--port", "0"],
        cwd=ROOT,
        env=env,
        stdout=subprocess.PIPE,
        stderr=subprocess.STDOUT,
        text=True,
    )
    assert process.stdout is not None
    ready = process.stdout.readline().strip()
    match = re.search(r"ready at (http://\S+)", ready)
    if not match:
        process.terminate()
        output = process.communicate(timeout=5)[0]
        raise RuntimeError(f"Could not start {script}: {ready}\n{output}")
    return process, match.group(1)


def stop_server(process: subprocess.Popen[str]) -> None:
    if process.poll() is None:
        process.terminate()
        try:
            process.wait(timeout=5)
        except subprocess.TimeoutExpired:
            process.kill()
            process.wait(timeout=5)
    if process.stdout:
        process.stdout.close()


def verify_records(path: Path) -> None:
    from tools.personal_records.store import best_score, normalize_play

    plays = json.loads(path.read_text(encoding="utf-8"))
    assert len(plays) == 3, f"expected two completed plays and one import, got {len(plays)}"
    perfect, shifted, imported = plays
    assert perfect["score"] == 8_000 and perfect["accuracy"] == 1.0
    assert shifted["score"] == 5_600 and shifted["accuracy"] == 0.7
    assert perfect["chart"]["difficulty"] == "Warmup" and perfect["rate"] == 1
    assert perfect["score_mode"] == "maniaforge-practice-v1" and perfect["combo"] == 8
    assert isinstance(perfect["played_at"], str) and perfect["played_at"], "completed plays include a timestamp"
    assert imported["score"] == 5_600, "the imported legacy result is retained"
    assert perfect["chart_id"] == shifted["chart_id"], "same sample chart keeps one identity"

    legacy = dict(perfect)
    legacy.pop("chart_id")
    legacy_id = normalize_play(legacy)["chart_id"]
    assert legacy_id == normalize_play(legacy)["chart_id"], "legacy chart identity is stable"
    different_chart = dict(legacy, chart={**legacy["chart"], "difficulty": "Another chart"})
    assert normalize_play(different_chart)["chart_id"] != legacy_id, "different chart metadata stays distinct"

    assert best_score(plays, perfect)["score"] == 8_000, "the higher score is the personal best"
    other_mode = dict(perfect, score_mode="incompatible-score-mode")
    assert best_score(plays, other_mode) is None, "incompatible score modes never share a best score"
    other_rate = dict(perfect, rate=1.25)
    assert best_score(plays, other_rate) is None, "different playback rates never share a best score"


def main() -> None:
    with tempfile.TemporaryDirectory(prefix=".personal-records-smoke-", dir=ROOT) as scratch:
        records_file = Path(scratch) / "records.json"
        env = os.environ.copy()
        env["MANIAFORGE_RECORDS_FILE"] = str(records_file)
        env["PYTHONUNBUFFERED"] = "1"
        processes: list[subprocess.Popen[str]] = []
        try:
            ghost_race, race_base = start_server(ROOT / "tools/ghost_race/serve.py", env)
            processes.append(ghost_race)
            personal_records, records_base = start_server(ROOT / "tools/personal_records/serve.py", env)
            processes.append(personal_records)

            page = urlopen(records_base, timeout=5).read().decode("utf-8")
            assert "Personal Records" in page, "records page boots from its local server"
            env.update({
                "GHOST_RACE_BASE": race_base,
                "PERSONAL_RECORDS_BASE": records_base,
            })
            subprocess.run(
                ["node", "scripts/smoke-personal-records.cjs"],
                cwd=ROOT,
                env=env,
                check=True,
            )
            verify_records(records_file)
            print("personal records checks: chart identity, score-mode separation, and best-score selection")
        finally:
            for process in reversed(processes):
                stop_server(process)


if __name__ == "__main__":
    main()
