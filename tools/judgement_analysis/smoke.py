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
from urllib.parse import parse_qs, urlparse
from urllib.request import urlopen

os.environ.setdefault("PLAYWRIGHT_BROWSERS_PATH", str(Path(os.environ.get("TMPDIR", "/tmp")) / "venv" / "browsers"))

from playwright.sync_api import sync_playwright

ROOT = Path(__file__).resolve().parents[2]
CHART = ROOT / "tools/judgement_analysis/fixtures/judgement-short.osu"


def free_port() -> int:
    with socket.socket() as listener:
        listener.bind(("127.0.0.1", 0))
        return listener.getsockname()[1]


def press_at_chart_time(page, key: str, chart_time_ms: float) -> None:
    page.evaluate(
        """({key, chartTimeMs}) => new Promise(resolve => {
          const timeline = document.querySelector('#timeline-position');
          function scheduleHit(frameTime) {
            const position = Number(timeline.value);
            if (position < chartTimeMs - 120) {
              requestAnimationFrame(scheduleHit);
              return;
            }
            const event = new KeyboardEvent('keydown', { key, bubbles: true });
            Object.defineProperty(event, 'timeStamp', {
              // `position` is rendered by the game frame, so anchor the input
              // to that same frame timestamp instead of the later wall clock.
              value: frameTime + chartTimeMs - position
            });
            document.dispatchEvent(event);
            resolve();
          }
          requestAnimationFrame(scheduleHit);
        })""",
        {"key": key, "chartTimeMs": chart_time_ms},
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
            assert not page.locator("#loop-enabled").is_checked()

            page.locator("#start-button").click()
            # The player normalizes the fixture notes to 0/1000/2000 ms.
            # Wait for playback before scheduling the first near-zero hit; the
            # timeline stays at zero throughout the countdown.
            page.wait_for_function("document.querySelector('#race-state').textContent.includes('练习中')")
            # Use corrected errors of -15/+45 ms, then leave the final note unplayed.
            press_at_chart_time(page, "s", 10)
            page.keyboard.up("s")
            press_at_chart_time(page, "d", 1070)
            page.keyboard.up("d")
            # Settlement is the durable signal that the round finished. Avoid
            # polling transient animation-frame state or a slider that resets
            # when looping starts another round.
            page.locator("#judgement-analysis").wait_for(state="visible", timeout=15_000)
            run = page.evaluate("JSON.parse(sessionStorage.getItem('maniaforge.judgement-analysis.v1'))")
            assert run["timing_offset_ms"] == 25
            assert len(run["records"]) == 3, run["records"]
            assert run["records"][0]["error_ms"] is not None and run["records"][0]["error_ms"] < 0, run["records"]
            assert run["records"][1]["error_ms"] > 0, run["records"]
            assert run["records"][2]["judgment"] == "miss" and run["records"][2]["error_ms"] is None, run["records"]

            page.locator("#judgement-analysis").click()
            page.wait_for_url("**/judgement-analysis/")
            analysis = page.locator("#phrase-summary")
            analysis.wait_for(state="visible", timeout=10_000)
            assert "本局时机" in page.locator("#phrases-title").inner_text()
            segments = page.locator("#phrase-summary .phrase-card")
            assert segments.count() == 1, "三次判定都应归入同一个固定乐段"
            summary = segments.first.inner_text()
            assert segment_count(summary, r"早击") == 1, (summary, run["records"])
            assert segment_count(summary, r"晚击") == 1, summary
            assert segment_count(summary, r"样本数") == 2, summary
            assert segment_count(summary, r"漏击") == 1, summary

            markers = page.locator("#song-timeline .timeline-marker")
            assert markers.count() == 3, "时间轴应逐条标出本局真实判定事件"
            events = page.locator("#song-timeline .timeline-event")
            assert events.count() == 3, "每条判定事件都应有可见且可点击的毫秒标签"
            labels = []
            for marker in markers.all():
                labels.append(" ".join(filter(None, [
                    marker.get_attribute("aria-label"), marker.inner_text(), marker.get_attribute("title"),
                    marker.get_attribute("data-label")
                ])))
            event_labels = [event.inner_text() for event in events.all()]
            assert all(re.search(r"\d{2}:\d{2}\.\d", label) for label in event_labels), event_labels
            assert any(re.search(r"提前\s+\d+\s*ms", label) for label in event_labels), event_labels
            assert any(re.search(r"滞后\s+\d+\s*ms", label) for label in event_labels), event_labels
            assert any(re.search(r"提前\s+\d+\s*ms", label) for label in labels), labels
            assert any(re.search(r"滞后\s+\d+\s*ms", label) for label in labels), labels
            miss_labels = [label for label in labels if "漏击" in label]
            assert len(miss_labels) == 1 and "无命中偏差" in miss_labels[0], labels
            assert not re.search(r"(?:提前|滞后)\s+\d+\s*ms", miss_labels[0]), miss_labels
            event_misses = [label for label in event_labels if "漏击" in label]
            assert len(event_misses) == 1 and "无命中偏差" in event_misses[0], event_labels
            assert not re.search(r"(?:提前|滞后)\s+\d+\s*ms", event_misses[0]), event_labels

            late_index = next(index for index, label in enumerate(labels) if re.search(r"滞后\s+\d+\s*ms", label))
            late_time = run["records"][late_index]["time_ms"]
            with page.expect_popup() as popup_info:
                events.nth(late_index).click()
            practice_page = popup_info.value
            practice_page.wait_for_load_state("domcontentloaded")
            practice_page.wait_for_function(
                "document.querySelector('#chart-title')?.textContent.includes('判定分析冒烟短谱')"
            )
            practice_page.wait_for_function(
                "expected => Math.abs(Number(document.querySelector('#timeline-position').value) - expected) < 100",
                arg=late_time,
            )
            practice_url = urlparse(practice_page.url)
            assert practice_url.path == "/", practice_page.url
            assert parse_qs(practice_url.query).get("position") == [str(late_time)], practice_page.url
            assert analysis.is_visible(), "打开时间轴标记后原结算分析仍应显示"
            assert segments.count() == 1
            practice_page.close()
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
