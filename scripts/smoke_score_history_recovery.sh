#!/usr/bin/env bash
set -euo pipefail

ROOT=$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.." && pwd)
SCRATCH=$(mktemp -d "$ROOT/.score-history-recovery.XXXXXX")
mkdir -p "$SCRATCH/tmp"
export TMPDIR="$SCRATCH/tmp"

cleanup() {
  local status=$?
  trap - EXIT
  rm -rf -- "$SCRATCH"
  exit "$status"
}
trap cleanup EXIT

python3 - "$ROOT" "$SCRATCH" <<'PY'
from __future__ import annotations

import hashlib
import json
import os
import signal
import socket
import subprocess
import sys
import tempfile
import time
from pathlib import Path
from types import SimpleNamespace
from urllib.parse import urlencode
from urllib.request import urlopen

ROOT = Path(sys.argv[1]).resolve()
SCRATCH = Path(sys.argv[2]).resolve()
sys.path.insert(0, str(ROOT))

import tools.score_history.smoke as smoke
from playwright.sync_api import expect, sync_playwright


preserved_directories: list[Path] = []


class PreservedSmokeDirectory:
    def __init__(self, prefix: str, dir: str | None = None):
        if prefix != ".score-history-smoke-" or Path(dir or "").resolve() != ROOT:
            raise RuntimeError("拒绝创建冒烟专属目录以外的临时目录")
        self.path = Path(tempfile.mkdtemp(prefix=prefix, dir=SCRATCH))

    def __enter__(self) -> str:
        return str(self.path)

    def __exit__(self, exc_type, exc_value, traceback) -> bool:
        preserved_directories.append(self.path)
        return False


smoke.tempfile = SimpleNamespace(TemporaryDirectory=PreservedSmokeDirectory)


def free_port() -> int:
    with socket.socket() as listener:
        listener.bind(("127.0.0.1", 0))
        return listener.getsockname()[1]


def stop_server(process: subprocess.Popen | None) -> None:
    if process is None or process.poll() is not None:
        return
    process.terminate()
    try:
        process.wait(timeout=5)
    except subprocess.TimeoutExpired:
        process.kill()
        process.wait(timeout=5)


def start_history_server(records_file: Path) -> tuple[subprocess.Popen, str]:
    port = free_port()
    environment = os.environ.copy()
    environment["MANIAFORGE_SCORE_HISTORY_FILE"] = str(records_file)
    environment["MANIAFORGE_RECORDS_FILE"] = str(records_file)
    process = subprocess.Popen(
        [
            sys.executable,
            "-u",
            str(ROOT / "tools/score_history/serve.py"),
            "--host",
            "127.0.0.1",
            "--port",
            str(port),
        ],
        cwd=ROOT,
        env=environment,
        stdout=subprocess.DEVNULL,
        stderr=subprocess.DEVNULL,
    )
    base_url = f"http://127.0.0.1:{port}/"
    deadline = time.monotonic() + 10
    while time.monotonic() < deadline:
        if process.poll() is not None:
            raise RuntimeError("重启后的成绩历史服务未能启动")
        try:
            with urlopen(base_url + "api/history", timeout=1):
                return process, base_url
        except OSError:
            time.sleep(0.1)
    stop_server(process)
    raise RuntimeError("重启后的成绩历史服务未能就绪")


def fetch_json(url: str) -> dict:
    with urlopen(url, timeout=5) as response:
        return json.load(response)


def run() -> None:
    history_server = None
    try:
        print("开始真实游玩并保存隔离成绩……", flush=True)
        smoke.run_smoke()
        if len(preserved_directories) != 1:
            raise RuntimeError("未能准确保留本次冒烟成绩目录")

        records_file = preserved_directories[0] / "scores.json"
        if not records_file.is_file():
            raise RuntimeError("真实游玩未生成成绩文件")
        before = records_file.read_bytes()
        before_hash = hashlib.sha256(before).hexdigest()
        records = json.loads(before)
        if not isinstance(records, list) or len(records) != 3:
            raise RuntimeError(f"预期保留 3 条真实成绩，实际 {len(records) if isinstance(records, list) else '格式错误'}")

        print("真实游玩完成；现在重启独立成绩历史服务……", flush=True)
        history_server, base_url = start_history_server(records_file)
        all_records = fetch_json(base_url + "api/history")
        if len(all_records.get("records", [])) != 3:
            raise RuntimeError("重启后 API 未读取到全部 3 条成绩")

        latest_four_lanes = next(
            record
            for record in records
            if record["chart"]["difficulty"] == "Four Lanes"
            and record["score"] == max(
                item["score"] for item in records if item["chart"]["difficulty"] == "Four Lanes"
            )
        )
        song_id = latest_four_lanes["song_id"]
        difficulty = latest_four_lanes["chart"]["difficulty"]
        query = urlencode({"song_id": song_id, "difficulty": difficulty})
        filtered = fetch_json(base_url + "api/history?" + query)
        summary = fetch_json(base_url + "api/summary?" + query)
        if len(filtered.get("records", [])) != 2:
            raise RuntimeError("重启后筛选结果不是 2 条同曲成绩")
        expected_score = latest_four_lanes["score"]
        if not summary.get("best") or summary["best"]["score"] != expected_score:
            raise RuntimeError("重启后个人最佳分与持久化成绩不符")
        if not summary.get("recent") or summary["recent"]["score"] != expected_score:
            raise RuntimeError("重启后最近成绩与持久化成绩不符")

        page_errors: list[str] = []
        with sync_playwright() as playwright:
            browser = playwright.chromium.launch()
            try:
                page = browser.new_page()
                page.set_default_timeout(10_000)
                page.on("pageerror", lambda error: page_errors.append(str(error)))
                page.goto(base_url + "?" + query, wait_until="domcontentloaded")
                expect(page.locator("#record-count")).to_have_text("2 条记录")
                expect(page.locator("#song-filter")).to_have_value(song_id)
                expect(page.locator("#difficulty-filter")).to_have_value(difficulty)
                expect(page.locator("#best-score")).to_have_text(f"{expected_score:,}")
                expect(page.locator("#recent-score")).to_have_text(f"{expected_score:,}")
                expect(page.locator("#history-body tr")).to_have_count(2)
                expect(page.locator(".trend-point")).to_have_count(2)
                page.reload(wait_until="domcontentloaded")
                expect(page.locator("#record-count")).to_have_text("2 条记录")
                expect(page.locator("#best-score")).to_have_text(f"{expected_score:,}")
                expect(page.locator("#recent-score")).to_have_text(f"{expected_score:,}")
                if page_errors:
                    raise RuntimeError("成绩历史页出现浏览器错误：" + "；".join(page_errors))
            finally:
                browser.close()

        after_hash = hashlib.sha256(records_file.read_bytes()).hexdigest()
        if before_hash != after_hash:
            raise RuntimeError("只读恢复验证期间成绩文件发生变化")
        print("恢复验证通过：重启后读取 3 条成绩，最佳分、最近分和页面刷新均正确；成绩文件未被改写。", flush=True)
    finally:
        stop_server(history_server)


try:
    run()
except KeyboardInterrupt:
    print("冒烟验证已中断。", file=sys.stderr)
    raise SystemExit(130)
except Exception as error:
    print(f"冒烟验证失败：{error}", file=sys.stderr)
    raise SystemExit(1)
PY
