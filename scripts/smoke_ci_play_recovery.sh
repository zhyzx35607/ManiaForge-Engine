#!/usr/bin/env bash
set -Eeuo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
HEAD_SHA="$(git -C "$ROOT" rev-parse HEAD 2>/dev/null || printf 'unknown')"
SCRATCH=""
BUILD_STATUS=NOT_RUN
CLI_RUN_STATUS=NOT_RUN
VALIDATION_STATUS=NOT_RUN

report_result() {
    local exit_status=$?
    trap - EXIT
    if [[ -n "$SCRATCH" ]] && ! rm -rf -- "$SCRATCH"; then
        printf '无法清理临时目录：%s\n' "$SCRATCH" >&2
        if [[ "$exit_status" -eq 0 ]]; then
            exit_status=1
        fi
    fi
    printf 'head_sha=%s\n' "$HEAD_SHA"
    printf 'build_status=%s\n' "$BUILD_STATUS"
    printf 'cli_run_status=%s\n' "$CLI_RUN_STATUS"
    printf 'validation_status=%s\n' "$VALIDATION_STATUS"
    printf 'exit_status=%s\n' "$exit_status"
    exit "$exit_status"
}
trap 'report_result' EXIT
trap 'exit 130' INT
trap 'exit 143' TERM

SCRATCH="$(mktemp -d "${TMPDIR:-/tmp}/maniaforge-ci-play-recovery.XXXXXX")"
TARGET_DIR="${CARGO_TARGET_DIR:-"$ROOT/target"}"

printf 'CLI 冒烟：仅验证真实命令行，不覆盖浏览器游玩或 section_practice。\n'
printf '构建命令：cargo build --release --locked --manifest-path %s --target-dir %s -p mania-cli --bin maniaforge\n' "$ROOT/Cargo.toml" "$TARGET_DIR"
BUILD_STATUS=FAIL
cargo build --release --locked --manifest-path "$ROOT/Cargo.toml" --target-dir "$TARGET_DIR" -p mania-cli --bin maniaforge
BUILD_STATUS=PASS

MANIAFORGE="$TARGET_DIR/release/maniaforge"
SAMPLE_INPUT="$SCRATCH/sample.osu"
HELP_OUTPUT="$SCRATCH/help.txt"
CHART_OUTPUT="$SCRATCH/chart.json"
RATING_OUTPUT="$SCRATCH/rating.json"
SCORE_OUTPUT="$SCRATCH/score.json"
SCORE_REPEAT="$SCRATCH/score-repeat.json"

CLI_RUN_STATUS=FAIL
cp "$ROOT/crates/mania-chart-converter/fixtures/synthetic.osu" "$SAMPLE_INPUT"
printf '临时夹具与输出：%s（退出时清理；可用 tee 保留完整执行日志）\n' "$SCRATCH"
printf '运行命令：%s --help\n' "$MANIAFORGE"
"$MANIAFORGE" --help > "$HELP_OUTPUT"
printf '运行命令：%s inspect %s --json\n' "$MANIAFORGE" "$SAMPLE_INPUT"
"$MANIAFORGE" inspect "$SAMPLE_INPUT" --json > "$CHART_OUTPUT"
printf '运行命令：%s rating %s --accuracy 0.97\n' "$MANIAFORGE" "$SAMPLE_INPUT"
"$MANIAFORGE" rating "$SAMPLE_INPUT" --accuracy 0.97 > "$RATING_OUTPUT"
printf '运行命令：%s score --synthetic --json（运行两次）\n' "$MANIAFORGE"
"$MANIAFORGE" score --synthetic --json > "$SCORE_OUTPUT"
"$MANIAFORGE" score --synthetic --json > "$SCORE_REPEAT"
CLI_RUN_STATUS=PASS

VALIDATION_STATUS=FAIL
cmp "$SCORE_OUTPUT" "$SCORE_REPEAT"
python3 - "$HELP_OUTPUT" "$CHART_OUTPUT" "$RATING_OUTPUT" "$SCORE_OUTPUT" <<'PY'
import json
import math
import sys
from pathlib import Path

help_text = Path(sys.argv[1]).read_text(encoding="utf-8")
assert "maniaforge <命令>" in help_text
assert "score --synthetic [--json]" in help_text

chart = json.loads(Path(sys.argv[2]).read_text(encoding="utf-8"))
assert chart["keys"] == 4
assert len(chart["hit_objects"]) == 2
assert sum(object_["is_hold"] for object_ in chart["hit_objects"]) == 1

rating = json.loads(Path(sys.argv[3]).read_text(encoding="utf-8"))
assert rating["accuracy"] == 0.97
assert math.isfinite(rating["performance_points"])
assert rating["performance_points"] > 0

report = json.loads(Path(sys.argv[4]).read_text(encoding="utf-8"))
assert report["schema_version"] == 1
assert report["algorithm"] == "maniaforge-performance-rating-v1"
assert report["object_count"] == 100
assert report["score"] == {
    "marvelous": 90,
    "perfect": 6,
    "great": 3,
    "good": 1,
    "ok": 0,
    "miss": 0,
}
assert math.isfinite(report["accuracy"]["value"])
assert math.isfinite(report["difficulty"]["value"])
assert math.isfinite(report["aggregation"]["total"])
assert report["aggregation"]["total"] > 0
print(f"样例谱面：{chart['keys']} 键，{len(chart['hit_objects'])} 个物件，含 1 个长按。")
print(f"样例评级：accuracy={rating['accuracy']:.2f}，performance_points={rating['performance_points']:.6f}。")
print(f"合成成绩：object_count={report['object_count']}，total={report['aggregation']['total']:.6f}，两次 JSON 输出完全一致。")
PY
VALIDATION_STATUS=PASS

printf 'CLI 冒烟通过：release 构建、样例输入、评级和确定性合成成绩均正常。\n'
