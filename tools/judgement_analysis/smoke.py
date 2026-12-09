#!/usr/bin/env python3
"""真实浏览器冒烟：真实判定、结算乐段统计和可点击时间轴。"""
from __future__ import annotations

import json
import os
import re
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


def segment_count(segment_text: str, label_pattern: str) -> int:
    match = re.search(rf"(?:{label_pattern})\s*[：:]?\s*(\d+)", segment_text)
    if not match:
        raise AssertionError(f"乐段摘要缺少 {label_pattern!r} 计数：{segment_text!r}")
    return int(match.group(1))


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
                with urlopen(base, timeout=1):
                    break
            except (OSError, URLError):
                time.sleep(0.05)
        else:
            raise RuntimeError("练习播放器服务未能启动")

        # The app serves the stats module used by its settlement panel as a real asset.
        with urlopen(base + "judgement-analysis/stats.js", timeout=2) as response:
            assert response.status == 200
            assert b"analyzeRun" in response.read()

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
            page.wait_for_function("typeof window.JudgementLedger?.captureRun === 'function'")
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

            analysis = page.locator("#phrase-analysis")
            analysis.wait_for(state="visible", timeout=10_000)
            assert "本局乐段时机" in analysis.inner_text()
            segments = page.locator("#phrase-summary .phrase-segment")
            assert segments.count() == 1, "三次判定都应归入同一个固定乐段"
            summary = segments.first.inner_text()
            assert segment_count(summary, r"提前(?:击)?") == 1, summary
            assert segment_count(summary, r"滞后(?:击)?") == 1, summary
            assert segment_count(summary, r"(?:偏差)?样本(?:数)?") == 2, summary
            assert segment_count(summary, r"漏击") == 1, summary

            markers = page.locator("#judgement-timeline .judgement-marker")
            assert markers.count() == 3, "时间轴应逐条标出本局真实判定事件"
            labels = []
            for marker in markers.all():
                labels.append(" ".join(filter(None, [
                    marker.get_attribute("aria-label"), marker.inner_text(), marker.get_attribute("title")
                ])))
            assert any(re.search(r"提前\s+\d+\s*ms", label) for label in labels), labels
            assert any(re.search(r"滞后\s+\d+\s*ms", label) for label in labels), labels
            miss_labels = [label for label in labels if "漏击" in label]
            assert len(miss_labels) == 1 and "无命中偏差" in miss_labels[0], labels
            assert not re.search(r"(?:提前|滞后)\s+\d+\s*ms", miss_labels[0]), miss_labels

            early_index = next(index for index, label in enumerate(labels) if re.search(r"提前\s+\d+\s*ms", label))
            early_marker = markers.nth(early_index)
            early_marker.click()
            early_time = run["records"][early_index]["time_ms"]
            page.wait_for_function("expected => Math.abs(Number(document.querySelector('#timeline-position').value) - expected) < 100", early_time)
            assert analysis.is_visible(), "点击判定标记后结算分析仍应显示"
            assert segments.count() == 1

            # Seeking the ordinary playback timeline must keep the completed settlement intact.
            page.locator("#timeline-position").evaluate("""range => {
              range.value = '1500';
              range.dispatchEvent(new Event('input', { bubbles: true }));
              range.dispatchEvent(new Event('change', { bubbles: true }));
            }""")
            page.wait_for_function("Number(document.querySelector('#timeline-position').value) === 1500")
            assert analysis.is_visible(), "结算时间轴定位不应清空本局分析"
            assert page.locator("#judgement-analysis").is_visible()
            assert segments.count() == 1
            assert not page_errors, f"浏览器脚本异常：{page_errors}"
            browser.close()

        print("真实游戏冒烟通过：结算页按乐段统计真实提前、滞后、样本和漏击，判定时间轴可定位且保留结算结果。")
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
