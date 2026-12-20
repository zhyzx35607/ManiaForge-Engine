#!/usr/bin/env python3
"""通过 maniaforge inspect/difficulty 核验合法谱面，并复验现有浏览器分析冒烟。"""

from __future__ import annotations

import argparse
import json
import math
import os
import shlex
import signal
import subprocess
import sys
import tempfile
from pathlib import Path
from typing import Any


ROOT = Path(__file__).resolve().parents[1]
CHART = ROOT / "tools/judgement_analysis/fixtures/hit-timing-two-sections.osu"
BROWSER_SMOKE = ROOT / "tools/judgement_analysis/smoke.py"
TIMEOUT_SECONDS = 180
SUCCESS_MESSAGE = (
    "真实游戏冒烟通过：两个固定乐段各记录真实提前、滞后与漏击；"
    "时间轴可定位；空输入新局清空旧数据且只显示漏击。"
)


class ValidationError(RuntimeError):
    """表示正式入口输出不符合既定分析契约。"""


def require(condition: bool, message: str) -> None:
    if not condition:
        raise ValidationError(message)


def close_enough(actual: Any, expected: float) -> bool:
    return isinstance(actual, (int, float)) and math.isfinite(float(actual)) and math.isclose(
        float(actual), expected, rel_tol=1e-12, abs_tol=1e-12
    )


def terminate_process(process: subprocess.Popen[str]) -> tuple[str, str]:
    try:
        os.killpg(os.getpgid(process.pid), signal.SIGINT)
    except ProcessLookupError:
        pass
    try:
        return process.communicate(timeout=5)
    except subprocess.TimeoutExpired:
        try:
            os.killpg(os.getpgid(process.pid), signal.SIGKILL)
        except ProcessLookupError:
            pass
        return process.communicate()


def run_stage(
    name: str,
    command: list[str],
    run_directory: Path,
    environment: dict[str, str],
) -> dict[str, Any]:
    stage_directory = run_directory / name
    stage_directory.mkdir(parents=True, exist_ok=True)
    stdout_path = stage_directory / "stdout.log"
    stderr_path = stage_directory / "stderr.log"
    invocation_path = stage_directory / "invocation.json"
    invocation = {
        "name": name,
        "command": shlex.join(command),
        "argv": command,
        "cwd": str(ROOT),
        "environment": {
            key: environment[key]
            for key in ("TMPDIR", "CARGO_HOME", "CARGO_TARGET_DIR", "PLAYWRIGHT_BROWSERS_PATH")
            if key in environment
        },
        "timeout_seconds": TIMEOUT_SECONDS,
    }
    invocation_path.write_text(json.dumps(invocation, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
    print(f"[{name}] {invocation['command']}", flush=True)
    process = subprocess.Popen(
        command,
        cwd=ROOT,
        env=environment,
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
        text=True,
        encoding="utf-8",
        errors="replace",
        start_new_session=True,
    )
    timed_out = False
    try:
        stdout, stderr = process.communicate(timeout=TIMEOUT_SECONDS)
    except subprocess.TimeoutExpired:
        timed_out = True
        stdout, stderr = terminate_process(process)
    stdout_path.write_text(stdout, encoding="utf-8")
    stderr_path.write_text(stderr, encoding="utf-8")
    result: dict[str, Any] = {
        "name": name,
        "command": shlex.join(command),
        "exit_code": process.returncode,
        "timed_out": timed_out,
        "invocation_file": str(invocation_path),
        "stdout_file": str(stdout_path),
        "stderr_file": str(stderr_path),
    }
    return result


def read_json_output(stage: dict[str, Any]) -> dict[str, Any]:
    stdout = Path(stage["stdout_file"]).read_text(encoding="utf-8")
    try:
        parsed = json.loads(stdout)
    except json.JSONDecodeError as error:
        raise ValidationError(f"{stage['name']} 输出不是合法 JSON：{error}") from error
    require(isinstance(parsed, dict), f"{stage['name']} 输出顶层不是 JSON 对象")
    stage["parsed_output_file"] = str(Path(stage["stdout_file"]).with_name("parsed.json"))
    Path(stage["parsed_output_file"]).write_text(
        json.dumps(parsed, ensure_ascii=False, indent=2) + "\n", encoding="utf-8"
    )
    return parsed


def validate_inspect(chart: dict[str, Any]) -> None:
    require(chart.get("version") == 14, f"inspect version 错误：{chart.get('version')!r}")
    require(chart.get("keys") == 2, f"inspect keys 错误：{chart.get('keys')!r}")
    require(chart.get("timing_points") == [], f"inspect timing_points 错误：{chart.get('timing_points')!r}")
    require(chart.get("warnings") == [], f"inspect warnings 错误：{chart.get('warnings')!r}")
    objects = chart.get("hit_objects")
    require(isinstance(objects, list) and len(objects) == 6, f"inspect hit_objects 数量错误：{objects!r}")
    expected = [(1000, 0), (3000, 1), (8000, 0), (11000, 1), (12000, 0), (13000, 1)]
    for index, (obj, (time_ms, column)) in enumerate(zip(objects, expected, strict=True)):
        require(isinstance(obj, dict), f"inspect 第 {index} 个物件不是对象")
        require(obj.get("time") == time_ms, f"inspect 第 {index} 个物件时间错误：{obj!r}")
        require(obj.get("end_time") == time_ms, f"inspect 第 {index} 个物件结束时间错误：{obj!r}")
        require(obj.get("column") == column, f"inspect 第 {index} 个物件列错误：{obj!r}")
        require(obj.get("is_hold") is False, f"inspect 第 {index} 个物件不应为长按：{obj!r}")


def validate_difficulty(report: dict[str, Any]) -> None:
    require(report.get("schema_version") == 1, f"difficulty schema_version 错误：{report.get('schema_version')!r}")
    require(report.get("algorithm") == "maniaforge-lane-strain-v1", f"difficulty algorithm 错误：{report.get('algorithm')!r}")
    require(report.get("pp_model") == "maniaforge-local-pp-v1", f"difficulty pp_model 错误：{report.get('pp_model')!r}")
    require(report.get("object_count") == 6, f"difficulty object_count 错误：{report.get('object_count')!r}")
    require(close_enough(report.get("star_rating"), 1.5811388300841898), f"difficulty star_rating 错误：{report.get('star_rating')!r}")
    require(close_enough(report.get("performance_points"), 1.7378629580565461), f"difficulty performance_points 错误：{report.get('performance_points')!r}")
    require(report.get("diagnostics") == ["sparse_chart_estimate"], f"difficulty diagnostics 错误：{report.get('diagnostics')!r}")

    lane_strain = report.get("lane_strain")
    require(isinstance(lane_strain, list) and len(lane_strain) == 2, f"difficulty lane_strain 错误：{lane_strain!r}")
    require(all(isinstance(value, (int, float)) and math.isfinite(float(value)) and value >= 0 for value in lane_strain), f"difficulty lane_strain 含非法数值：{lane_strain!r}")

    expected_events = [(0, 1000, 0), (1, 3000, 1), (2, 8000, 0), (3, 11000, 1), (4, 12000, 0), (5, 13000, 1)]
    events = report.get("contributing_events")
    require(isinstance(events, list) and len(events) == 6, f"difficulty contributing_events 数量错误：{events!r}")
    for index, (event, expected) in enumerate(zip(events, expected_events, strict=True)):
        require(isinstance(event, dict), f"difficulty 第 {index} 个 contributing event 不是对象")
        require((event.get("index"), event.get("time"), event.get("lane")) == expected, f"difficulty 第 {index} 个 contributing event 错误：{event!r}")

    expected_starts = [800, 2800, 8000, 10800, 12000, 12800]
    sections = report.get("sections")
    require(isinstance(sections, list) and len(sections) == 6, f"difficulty sections 数量错误：{sections!r}")
    for index, (section, start_time) in enumerate(zip(sections, expected_starts, strict=True)):
        require(isinstance(section, dict), f"difficulty 第 {index} 个 section 不是对象")
        require(section.get("start_time") == start_time, f"difficulty 第 {index} 个 section 起点错误：{section!r}")
        require(section.get("object_count") == 1, f"difficulty 第 {index} 个 section 物件数错误：{section!r}")
        require(section.get("note_indices") == [index], f"difficulty 第 {index} 个 section 归属错误：{section!r}")


def write_result(run_directory: Path, result: dict[str, Any]) -> Path:
    result_path = run_directory / "result.json"
    result_path.write_text(json.dumps(result, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
    return result_path


def main() -> int:
    parser = argparse.ArgumentParser(
        description=__doc__,
        epilog=(
            "日志写入 $TMPDIR/mania-rust-recovery-*/result.json 及各阶段的 stdout.log、stderr.log；"
            "未设置 TMPDIR 时使用系统临时目录。Playwright 环境沿用 tools/judgement_analysis/smoke.py。"
        ),
    )
    parser.parse_args()
    temporary_root = Path(os.environ.get("TMPDIR") or tempfile.gettempdir())
    temporary_root.mkdir(parents=True, exist_ok=True)
    run_directory = Path(tempfile.mkdtemp(prefix="mania-rust-recovery-", dir=temporary_root))
    environment = os.environ.copy()
    result: dict[str, Any] = {
        "cwd": str(ROOT),
        "chart": str(CHART),
        "timeout_seconds": TIMEOUT_SECONDS,
        "run_directory": str(run_directory),
        "stages": [],
        "success": False,
    }

    stages = [
        (
            "rust-inspect",
            ["cargo", "run", "--quiet", "--locked", "-p", "mania-cli", "--bin", "maniaforge", "--", "inspect", str(CHART), "--json"],
        ),
        (
            "rust-difficulty",
            ["cargo", "run", "--quiet", "--locked", "-p", "mania-cli", "--bin", "maniaforge", "--", "difficulty", str(CHART), "--json"],
        ),
        ("browser-analysis", [sys.executable, str(BROWSER_SMOKE)]),
    ]

    try:
        for name, command in stages:
            stage = run_stage(name, command, run_directory, environment)
            result["stages"].append(stage)
            write_result(run_directory, result)
            if stage["timed_out"]:
                raise ValidationError(f"{name} 超过 {TIMEOUT_SECONDS} 秒并已中止")
            require(stage["exit_code"] == 0, f"{name} 退出码为 {stage['exit_code']}")
            if name == "rust-inspect":
                parsed = read_json_output(stage)
                validate_inspect(parsed)
                stage["validation"] = "已核对 6 个 tap、时间、列、长按标志、空 timing_points 和 warnings"
            elif name == "rust-difficulty":
                parsed = read_json_output(stage)
                validate_difficulty(parsed)
                stage["validation"] = "已核对算法、星级、表现值、稀疏诊断、逐物件事件和六个乐段"
            else:
                stdout = Path(stage["stdout_file"]).read_text(encoding="utf-8")
                require(SUCCESS_MESSAGE in stdout, "浏览器冒烟未报告完整的分析结果提示")
                stage["validation"] = "已复验现有真实浏览器入口的判定、时间轴和空输入新局"
            write_result(run_directory, result)
            print(f"[{name}] {stage['validation']}", flush=True)
        result["success"] = True
        result["message"] = "正式 Rust inspect/difficulty 与现有浏览器分析冒烟均已通过"
        result_path = write_result(run_directory, result)
        print(f"{result['message']}；完整证据：{result_path}")
        return 0
    except (ValidationError, OSError, subprocess.SubprocessError) as error:
        result["failure"] = str(error)
        result_path = write_result(run_directory, result)
        print(f"恢复冒烟失败：{error}；完整证据：{result_path}", file=sys.stderr)
        return 1


if __name__ == "__main__":
    raise SystemExit(main())
