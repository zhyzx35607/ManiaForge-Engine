#!/usr/bin/env python3
"""使用仓库自带短谱运行真实判定分析恢复冒烟。"""

from __future__ import annotations

import argparse
import sys
from pathlib import Path


ROOT = Path(__file__).resolve().parents[1]
CHART = ROOT / "tools/judgement_analysis/fixtures/hit-timing-two-sections.osu"
EXPECTED_NOTES = [
    (0, 0),
    (1, 2000),
    (0, 7000),
    (1, 10000),
    (0, 11000),
    (1, 12000),
]


def verify_fixture() -> None:
    source = CHART.read_text(encoding="utf-8")
    if "Title: 双乐段判定分析冒烟短谱" not in source:
        raise RuntimeError(f"冒烟谱面标题不匹配：{CHART}")
    if "Mode: 3" not in source or "CircleSize: 2" not in source:
        raise RuntimeError("冒烟谱面必须是 osu!mania 双键谱面")

    hit_objects_text = source.partition("[HitObjects]")[2]
    if not hit_objects_text:
        raise RuntimeError("冒烟谱面缺少 [HitObjects] 段")

    parsed_notes: list[tuple[int, int]] = []
    for line in hit_objects_text.splitlines():
        fields = line.strip().split(",")
        if len(fields) < 5:
            continue
        x, time_ms, object_type = int(fields[0]), int(fields[2]), int(fields[3])
        if object_type & 1 == 0:
            raise RuntimeError(f"冒烟谱面包含非单击音符：{line}")
        if x not in (64, 320):
            raise RuntimeError(f"冒烟谱面包含未知轨道：{line}")
        parsed_notes.append((0 if x == 64 else 1, time_ms))

    if not parsed_notes:
        raise RuntimeError("冒烟谱面没有可判定音符")

    first_time_ms = min(time_ms for _, time_ms in parsed_notes)
    normalized_notes = [(column, time_ms - first_time_ms) for column, time_ms in parsed_notes]
    if normalized_notes != EXPECTED_NOTES:
        raise RuntimeError(
            "冒烟谱面音符与自动击键步骤不一致，"
            f"实际为 {normalized_notes!r}，预期为 {EXPECTED_NOTES!r}"
        )


def main() -> None:
    parser = argparse.ArgumentParser(
        description=(
            "用法 python3 scripts/smoke_mania_judgement_recovery.py [-h]\n\n"
            "核对双键短谱，再启动真实 Chromium，验证判定记录、乐段统计、时间轴定位和新局数据清理。"
        ),
        usage=argparse.SUPPRESS,
        formatter_class=argparse.RawDescriptionHelpFormatter,
        add_help=False,
    )
    parser.add_argument_group("选项").add_argument("-h", "--help", action="help", help="显示帮助并退出")
    _, unknown = parser.parse_known_args()
    if unknown:
        parser.exit(2, f"无法识别参数 {' '.join(unknown)}，运行 --help 查看用法。\n")

    verify_fixture()
    print(f"输入谱面通过：{CHART.relative_to(ROOT)}，双键及六个预期音符均匹配。", flush=True)

    sys.path.insert(0, str(ROOT))
    from tools.judgement_analysis.smoke import main as run_real_browser_smoke

    run_real_browser_smoke()


if __name__ == "__main__":
    try:
        main()
    except KeyboardInterrupt:
        print("判定分析恢复冒烟已中断。", file=sys.stderr)
        raise SystemExit(130)
    except Exception as error:
        print(f"判定分析恢复冒烟失败（{type(error).__name__}）：{error}", file=sys.stderr)
        raise
