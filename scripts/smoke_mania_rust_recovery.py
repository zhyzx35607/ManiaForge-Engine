#!/usr/bin/env python3
"""Run the official judgement-analysis browser smoke and retain its output."""

from __future__ import annotations

import json
import os
import shlex
import signal
import subprocess
import sys
import tempfile
from pathlib import Path


ROOT = Path(__file__).resolve().parents[1]
SMOKE = ROOT / "tools/judgement_analysis/smoke.py"
SUCCESS_MESSAGE = (
    "真实游戏冒烟通过：两个固定乐段各记录真实提前、滞后与漏击；"
    "时间轴可定位；空输入新局清空旧数据且只显示漏击。"
)
TIMEOUT_SECONDS = 180


def stop_process(process: subprocess.Popen[str]) -> tuple[str, str]:
    process.send_signal(signal.SIGINT)
    try:
        return process.communicate(timeout=5)
    except subprocess.TimeoutExpired:
        process.kill()
        return process.communicate()


def main() -> None:
    temporary_root = os.environ.get("TMPDIR") or tempfile.gettempdir()
    run_directory = Path(tempfile.mkdtemp(prefix="mania-rust-recovery-", dir=temporary_root))
    stdout_path = run_directory / "stdout.log"
    stderr_path = run_directory / "stderr.log"
    invocation_path = run_directory / "invocation.json"
    result_path = run_directory / "result.json"
    command = [sys.executable, str(SMOKE)]
    child_environment = os.environ.copy()
    relevant_environment = {
        key: child_environment[key]
        for key in ("TMPDIR", "PLAYWRIGHT_BROWSERS_PATH")
        if key in child_environment
    }
    invocation = {
        "command": shlex.join(command),
        "argv": command,
        "cwd": str(ROOT),
        "environment": relevant_environment,
        "timeout_seconds": TIMEOUT_SECONDS,
    }
    invocation_path.write_text(json.dumps(invocation, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")

    process = subprocess.Popen(
        command,
        cwd=ROOT,
        env=child_environment,
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
        text=True,
        encoding="utf-8",
        errors="replace",
    )
    timed_out = False
    try:
        stdout, stderr = process.communicate(timeout=TIMEOUT_SECONDS)
    except subprocess.TimeoutExpired:
        timed_out = True
        stdout, stderr = stop_process(process)

    stdout_path.write_text(stdout, encoding="utf-8")
    stderr_path.write_text(stderr, encoding="utf-8")
    success_message_found = SUCCESS_MESSAGE in stdout
    result = {
        "exit_code": process.returncode,
        "timed_out": timed_out,
        "success_message_found": success_message_found,
        "stdout_file": str(stdout_path),
        "stderr_file": str(stderr_path),
    }
    result_path.write_text(json.dumps(result, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")

    assert process.returncode == 0 and not timed_out, (
        f"Official judgement-analysis smoke failed. Evidence is in {run_directory}"
    )
    assert success_message_found, (
        f"Official smoke did not report the expected analysis result. Evidence is in {run_directory}"
    )
    print(f"Official judgement-analysis smoke passed. Evidence is in {run_directory}")


if __name__ == "__main__":
    main()
