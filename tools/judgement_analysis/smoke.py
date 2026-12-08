#!/usr/bin/env python3
"""真实浏览器冒烟：提前、滞后、漏击、逐轨道分析和失误片段入口。"""
from __future__ import annotations

import json
import os
import socket
import subprocess
import sys
import tempfile
import time
from pathlib import Path
from urllib.error import URLError
from urllib.request import urlopen

os.environ.setdefault("PLAYWRIGHT_BROWSERS_PATH", str(Path(os.environ.get("TMPDIR", "/tmp")) / "venv" / "browsers"))

from playwright.sync_api import sync_playwright

ROOT = Path(__file__).resolve().parents[2]
CHART = ROOT / "tools/judgement_analysis/fixtures/judgement-short.osu"


def free_port() -> int:
    with socket.socket() as listener:
        listener.bind(("127.0.0.1", 0))
        return listener.getsockname()[1]


def press_at(page, key: str, offset_ms: float) -> None:
    page.evaluate(
        """({key, offset}) => {
          const event = new KeyboardEvent('keydown', { key, bubbles: true });
          Object.defineProperty(event, 'timeStamp', { value: performance.now() + offset });
          document.dispatchEvent(event);
        }""",
        {"key": key, "offset": offset_ms},
    )


def main() -> None:
    port = free_port()
    temporary = tempfile.TemporaryDirectory(prefix="judgement-analysis-smoke-", dir=ROOT)
    temp_path = Path(temporary.name)
    settings_file = temp_path / "settings.json"
    settings_file.write_text(json.dumps({"timing_offset_ms": 25}), encoding="utf-8")
    environment = os.environ.copy()
    environment["MANIAFORGE_SETTINGS_PATH"] = str(settings_file)
    environment["MANIAFORGE_RECORDS_FILE"] = str(temp_path / "records.json")
    server = subprocess.Popen(
        [sys.executable, str(ROOT / "tools/ghost_race/serve.py"), "--host", "127.0.0.1", "--port", str(port)],
        cwd=ROOT,
        stdout=subprocess.DEVNULL,
        stderr=subprocess.DEVNULL,
        env=environment,
    )
    base = f"http://127.0.0.1:{port}/"
    try:
        for _ in range(100):
            if server.poll() is not None:
                raise RuntimeError("练习播放器服务提前退出")
            try:
                with urlopen(base + "judgement-analysis/", timeout=1):
                    break
            except (OSError, URLError):
                time.sleep(0.05)
        else:
            raise RuntimeError("练习播放器服务未能启动")

        page_errors: list[str] = []
        with sync_playwright() as playwright:
            browser = playwright.chromium.launch(headless=True)
            context = browser.new_context()
            page = context.new_page()
            page.set_default_timeout(10_000)
            page.on("pageerror", lambda error: page_errors.append(str(error)))
            page.goto(base, wait_until="domcontentloaded")
            page.locator("#ghost-select").select_option("target")
            page.locator("#chart-file").set_input_files(str(CHART))
            page.wait_for_function("document.querySelector('#chart-title').textContent.includes('判定分析冒烟短谱')")
            page.wait_for_function("!document.querySelector('#start-button').disabled")
            assert page.locator("#timing-offset-label").inner_text() == "当前输入偏移：+25.0 ms"
            page.locator("label.toggle:has(#loop-enabled) .switch").click()

            page.locator("#start-button").click()
            page.wait_for_function("document.querySelector('#race-state').textContent === '第 1 轮练习中'")
            press_at(page, "s", -60)
            page.keyboard.up("s")
            page.wait_for_function("Number(document.querySelector('#timeline-position').value) >= 1040")
            press_at(page, "d", 0)
            page.keyboard.up("d")

            page.locator("#judgement-analysis").wait_for(state="visible", timeout=10_000)
            run = page.evaluate("JSON.parse(sessionStorage.getItem('maniaforge.judgement-analysis.v1'))")
            assert run["timing_offset_ms"] == 25
            assert len(run["records"]) == 3, run["records"]
            assert run["records"][0]["error_ms"] < 0, run["records"]
            assert run["records"][1]["error_ms"] is not None and run["records"][1]["error_ms"] > 0, run["records"]
            assert run["records"][2]["judgment"] == "miss" and run["records"][2]["error_ms"] is None, run["records"]

            page.locator("#judgement-analysis").click()
            page.wait_for_url("**/judgement-analysis/")
            assert page.locator("#timing-offset").inner_text() == "+25.0 ms"
            assert page.locator(".lane-card").count() == 2
            assert page.locator(".lane-card").nth(0).locator(".count.early strong").inner_text() == "1"
            assert page.locator(".lane-card").nth(0).locator(".count.miss strong").inner_text() == "1"
            assert page.locator(".lane-card").nth(1).locator(".count.late strong").inner_text() == "1"
            assert page.locator(".lane-card").nth(1).locator(".count.hit strong").inner_text() == "1"
            has_negative_bar = page.locator(".lane-card").nth(0).locator(".hist-bar.negative").evaluate_all(
                "bars => bars.some(bar => parseFloat(bar.style.height) > 0)"
            )
            has_positive_bar = page.locator(".lane-card").nth(1).locator(".hist-bar.positive").evaluate_all(
                "bars => bars.some(bar => parseFloat(bar.style.height) > 0)"
            )
            assert has_negative_bar and has_positive_bar
            assert page.locator(".error-item").count() == 3

            with context.expect_page() as practice_page_info:
                page.locator(".error-item.is-miss .error-link").click()
            practice = practice_page_info.value
            practice.wait_for_load_state("domcontentloaded")
            practice.wait_for_function("document.querySelector('#chart-title').textContent.includes('判定分析冒烟短谱')")
            assert practice.locator("#point-a").inner_text() == "A 00:00.0"
            assert practice.locator("#point-b").inner_text() == "B 00:02.0"
            assert practice.locator("#position-readout").inner_text() == "播放位置 00:02.0"
            assert practice.locator("#clip-name").input_value() == "结算失误片段"
            practice.locator("#start-button").click()
            practice.wait_for_function("document.querySelector('#race-state').textContent.includes('倒计时')")
            assert not page_errors, f"浏览器脚本异常：{page_errors}"
            browser.close()

        print("真实游戏冒烟通过：输入偏移 +25 ms 生效，逐键分析正确区分提前、滞后和漏击，并从失误打开原谱建议片段。")
    finally:
        server.terminate()
        try:
            server.wait(timeout=5)
        except subprocess.TimeoutExpired:
            server.kill()
            server.wait(timeout=5)
        temporary.cleanup()


if __name__ == "__main__":
    main()
