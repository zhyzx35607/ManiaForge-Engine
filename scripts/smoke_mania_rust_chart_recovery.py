#!/usr/bin/env python3
"""Exercise the real Rust CLI against a temporary playable mania chart."""

from __future__ import annotations

import json
import os
import subprocess
import sys
import tempfile
from pathlib import Path


ROOT = Path(__file__).resolve().parents[1]
FIXTURE = """osu file format v14
[General]
Mode:3
[Difficulty]
CircleSize:4
[Metadata]
Title: Rust Chart Recovery Smoke
Artist: Smoke Fixture
Creator: maniaforge-ci
Version: Four-Key
[TimingPoints]
0,500,4,2,1,60,1,0
[HitObjects]
64,192,100,1,0
192,192,600,128,0,1200:0:0:0:0:
320,192,1500,1,0
448,192,2000,1,0
"""


def sanitized(text: str, scratch: Path) -> str:
    replacements = (
        (str(scratch), "<TMPDIR>"),
        (str(ROOT), "<REPO>"),
        (str(Path.home()), "<HOME>"),
    )
    for path, label in replacements:
        text = text.replace(path, label)
    return text


def main() -> int:
    temp_root = os.environ.get("TMPDIR") or None
    scratch = Path(tempfile.mkdtemp(prefix="mania-rust-chart-recovery-", dir=temp_root))
    fixture = scratch / "recovery-smoke.osu"
    command_log = scratch / "commands.log"
    fixture.write_text(FIXTURE, encoding="utf-8")

    command_log.write_text("", encoding="utf-8")
    outputs: dict[str, str] = {}
    for name, arguments in (
        ("difficulty", ["difficulty", str(fixture), "--json"]),
        ("inspect", ["inspect", str(fixture), "--json"]),
    ):
        command = [
            "cargo",
            "run",
            "--quiet",
            "--package",
            "mania-cli",
            "--bin",
            "maniaforge",
            "--",
            *arguments,
        ]
        try:
            result = subprocess.run(command, cwd=ROOT, capture_output=True, text=True, check=False)
        except OSError as error:
            (scratch / f"{name}.stdout.log").write_text("", encoding="utf-8")
            (scratch / f"{name}.stderr.log").write_text(
                sanitized(str(error), scratch) + "\n", encoding="utf-8"
            )
            print(f"失败：无法启动 Rust CLI；日志目录：{scratch}", file=sys.stderr)
            return 1

        (scratch / f"{name}.stdout.log").write_text(
            sanitized(result.stdout, scratch), encoding="utf-8"
        )
        (scratch / f"{name}.stderr.log").write_text(
            sanitized(result.stderr, scratch), encoding="utf-8"
        )
        with command_log.open("a", encoding="utf-8") as log:
            log.write(f"{name}: {sanitized(' '.join(command), scratch)}\n")
            log.write(f"{name}: exit_code={result.returncode}\n")
        if result.returncode != 0:
            print(
                f"失败：maniaforge {name} 返回 {result.returncode}；脱敏日志：{scratch}",
                file=sys.stderr,
            )
            return 1
        outputs[name] = result.stdout

    try:
        difficulty = json.loads(outputs["difficulty"])
        chart = json.loads(outputs["inspect"])
        assert difficulty["object_count"] == 4, "difficulty object count should be 4"
        assert difficulty["star_rating"] > 0, "difficulty star rating should be positive"
        assert difficulty["skills"]["hold"] > 0, "difficulty should include the hold note"
        assert isinstance(difficulty["diagnostics"], list)
        assert not any(
            diagnostic.startswith("parse_warning:") for diagnostic in difficulty["diagnostics"]
        )
        assert chart["metadata"]["title"] == "Rust Chart Recovery Smoke"
        assert chart["keys"] == 4
        assert len(chart["timing_points"]) == 1
        assert len(chart["hit_objects"]) == 4
        assert [note["column"] for note in chart["hit_objects"]] == [0, 1, 2, 3]
        assert chart["hit_objects"][1]["is_hold"] is True
        assert chart["hit_objects"][1]["end_time"] == 1200
        assert chart["warnings"] == []
    except (AssertionError, KeyError, TypeError, ValueError) as error:
        print(f"失败：Rust 谱面恢复结果与预期不符（{error}）", file=sys.stderr)
        print(f"脱敏日志目录：{scratch}", file=sys.stderr)
        return 1

    print(
        "通过：maniaforge difficulty 实际分析了 4K 谱面（4 个物件、1 个长按、"
        f"1 个节拍点，星级 {difficulty['star_rating']:.4f}）；"
        f"difficulty/inspect 均退出码为 0；脱敏命令与日志：{scratch}"
    )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
