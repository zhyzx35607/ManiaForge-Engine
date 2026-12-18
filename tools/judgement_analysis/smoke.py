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
CHART = ROOT / "tools/judgement_analysis/fixtures/hit-timing-two-sections.osu"


def free_port() -> int:
    with socket.socket() as listener:
        listener.bind(("127.0.0.1", 0))
        return listener.getsockname()[1]


def press_at_chart_time(page, key: str, chart_time_ms: float) -> None:
    page.evaluate(
        """({key, chartTimeMs}) => new Promise((resolve, reject) => {
          const timeline = document.querySelector('#timeline-position');
          const timeout = setTimeout(() => {
            reject(new Error(`时间轴在到达 ${chartTimeMs} ms 前停滞于 ${timeline.value} ms`));
          }, 10000);
          function scheduleHit(frameTime) {
            const position = Number(timeline.value);
            if (position < chartTimeMs - 120) {
              requestAnimationFrame(scheduleHit);
              return;
            }
            const code = key.length === 1 ? `Key${key.toUpperCase()}` : '';
            const event = new KeyboardEvent('keydown', { key, code, bubbles: true });
            Object.defineProperty(event, 'timeStamp', {
              // `position` is rendered by the game frame, so anchor the input
              // to that same frame timestamp instead of the later wall clock.
              value: frameTime + chartTimeMs - position
            });
            document.dispatchEvent(event);
            clearTimeout(timeout);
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
    temporary_root = Path(os.environ.get("TMPDIR", tempfile.gettempdir())).resolve()
    if temporary_root == ROOT or ROOT in temporary_root.parents:
        temporary_root = ROOT.parent
    temporary = tempfile.TemporaryDirectory(
        prefix="judgement-analysis-smoke-", dir=temporary_root
    )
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
            page.wait_for_function("document.querySelector('#chart-title').textContent.includes('双乐段判定分析冒烟短谱')")
            page.wait_for_function("!document.querySelector('#start-button').disabled")
            page.wait_for_function("typeof window.JudgementLedger?.captureRun === 'function'")
            assert page.locator("#timing-offset-label").inner_text() == "当前输入偏移：+25.0 ms"
            page.locator("#clear-clip").click()
            assert page.locator("#clip-range-label").inner_text().endswith("00:12.0")
            assert not page.locator("#loop-enabled").is_checked()
            page.locator("#timeline-position").evaluate("timeline => { timeline.step = '1'; }")

            page.locator("#start-button").click()
            # The player normalizes the six notes to 0/2000/7000/10000/11000/12000 ms.
            # There are three notes in each fixed ten-second phrase.
            page.wait_for_function("document.querySelector('#race-state').textContent.includes('练习中')")
            # Use corrected errors of -15/+45 ms in both phrases, then leave
            # each phrase's final note unplayed so the real engine records misses.
            press_at_chart_time(page, "s", 10)
            page.keyboard.up("s")
            press_at_chart_time(page, "d", 2070)
            page.keyboard.up("d")
            press_at_chart_time(page, "d", 10010)
            page.keyboard.up("d")
            press_at_chart_time(page, "s", 11070)
            page.keyboard.up("s")
            # Settlement is the durable signal that the round finished. Avoid
            # polling transient animation-frame state or a slider that resets
            # when looping starts another round.
            page.locator("#judgement-analysis").wait_for(state="visible", timeout=15_000)
            run = page.evaluate("JSON.parse(sessionStorage.getItem('maniaforge.judgement-analysis.v1'))")
            assert run["schema_version"] == 1
            assert run["chart_text"] == CHART.read_text(encoding="utf-8")
            assert run["timing_offset_ms"] == 25
            assert run["chart"] == {
                "title": "双乐段判定分析冒烟短谱",
                "artist": "ManiaForge",
                "difficulty": "两段提前滞后漏击",
                "keys": 2,
                "duration_ms": 12001,
            }, run["chart"]
            assert run["clip"] == {"start_ms": 0, "end_ms": 12001}, run["clip"]
            assert len(run["records"]) == 6, run["records"]
            assert [record["object_index"] for record in run["records"]] == list(range(6)), run["records"]
            assert [record["time_ms"] for record in run["records"]] == [0, 2000, 7000, 10000, 11000, 12000], run["records"]
            assert [record["column"] for record in run["records"]] == [0, 1, 0, 1, 0, 1], run["records"]
            for early, late, missed in (run["records"][:3], run["records"][3:]):
                assert early["error_ms"] is not None and early["error_ms"] < 0, run["records"]
                assert late["error_ms"] > 0, run["records"]
                assert missed["judgment"] == "miss" and missed["error_ms"] is None, run["records"]
            assert all(abs(record["error_ms"] + 15) <= 3 for record in (run["records"][0], run["records"][3])), run["records"]
            assert all(abs(record["error_ms"] - 45) <= 3 for record in (run["records"][1], run["records"][4])), run["records"]

            page.locator("#judgement-analysis").click()
            page.wait_for_url("**/judgement-analysis/")
            analysis = page.locator("#phrase-summary")
            analysis.wait_for(state="visible", timeout=10_000)
            assert "本局时机" in page.locator("#phrases-title").inner_text()
            segments = page.locator("#phrase-summary .phrase-card")
            assert segments.count() == 2, "十二秒谱面应归入两个固定十秒乐段"
            for segment in segments.all():
                summary = segment.inner_text()
                assert segment_count(summary, r"早击") == 1, (summary, run["records"])
                assert segment_count(summary, r"晚击") == 1, summary
                assert segment_count(summary, r"样本数") == 2, summary
                assert segment_count(summary, r"漏击") == 1, summary
                segment.locator("summary.phrase-overview").click()
                rows = segment.locator(".phrase-records .phrase-record")
                assert rows.count() == 3
                early_row = segment.locator(".phrase-record.early")
                late_row = segment.locator(".phrase-record.late")
                miss_row = segment.locator(".phrase-record.miss")
                assert early_row.count() == late_row.count() == miss_row.count() == 1
                assert "提前 15 ms" in early_row.inner_text(), rows.all_inner_texts()
                assert "滞后 45 ms" in late_row.inner_text(), rows.all_inner_texts()
                assert "漏击 · 无命中偏差" in miss_row.inner_text(), rows.all_inner_texts()

            markers = page.locator("#song-timeline .timeline-marker")
            assert markers.count() == 6, "时间轴应逐条标出本局真实判定事件"
            events = page.locator("#song-timeline .timeline-event")
            assert events.count() == 6, "每条判定事件都应有可见且可点击的毫秒标签"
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
            assert len(miss_labels) == 2 and all("无命中偏差" in label for label in miss_labels), labels
            assert all(not re.search(r"(?:提前|滞后)\s+\d+\s*ms", label) for label in miss_labels), miss_labels
            event_misses = [label for label in event_labels if "漏击" in label]
            assert len(event_misses) == 2 and all("无命中偏差" in label for label in event_misses), event_labels
            assert all(not re.search(r"(?:提前|滞后)\s+\d+\s*ms", label) for label in event_misses), event_misses

            late_index = next(index for index, label in enumerate(labels) if re.search(r"滞后\s+\d+\s*ms", label))
            late_time = run["records"][late_index]["time_ms"]
            with page.expect_popup() as popup_info:
                events.nth(late_index).click()
            practice_page = popup_info.value
            practice_page.wait_for_load_state("domcontentloaded")
            practice_page.wait_for_function(
                "document.querySelector('#chart-title')?.textContent.includes('双乐段判定分析冒烟短谱')"
            )
            practice_page.wait_for_function(
                "expected => Math.abs(Number(document.querySelector('#timeline-position').value) - expected) < 100",
                arg=late_time,
            )
            practice_url = urlparse(practice_page.url)
            assert practice_url.path == "/", practice_page.url
            assert parse_qs(practice_url.query).get("position") == [str(late_time)], practice_page.url
            assert analysis.is_visible(), "打开时间轴标记后原结算分析仍应显示"
            assert segments.count() == 2
            practice_page.close()

            # Return to the completed round in the same tab. Restarting it must
            # clear the real stored run before any input is received.
            page.go_back(wait_until="domcontentloaded")
            page.wait_for_url(base)
            page.wait_for_function("document.querySelector('#judgement-analysis').hidden === false")
            assert "双乐段判定分析冒烟短谱" in page.locator("#chart-title").inner_text()
            assert page.locator("#timeline-position").get_attribute("max") == "12001"
            assert page.locator("#clip-range-label").inner_text() == "练习片段 00:00.0–00:12.0"
            assert page.locator("#timeline-position").input_value() == "0"
            assert page.locator("#timeline-position").is_enabled()
            assert page.locator("#start-button").is_enabled()
            assert page.locator("#pause-button").is_disabled()
            assert not page.locator("#loop-enabled").is_checked()
            assert page.evaluate("sessionStorage.getItem('maniaforge.judgement-analysis.v1') !== null")
            page.locator("#start-button").click()
            assert page.evaluate("sessionStorage.getItem('maniaforge.judgement-analysis.v1')") is None
            assert page.locator("#judgement-analysis").is_hidden()
            page.wait_for_function("document.querySelector('#race-state').textContent.includes('练习中')")
            page.locator("#judgement-analysis").wait_for(state="visible", timeout=25_000)
            empty_run = page.evaluate("JSON.parse(sessionStorage.getItem('maniaforge.judgement-analysis.v1'))")
            assert empty_run["schema_version"] == 1
            assert empty_run["chart_text"] == run["chart_text"]
            assert empty_run["chart"] == run["chart"]
            assert empty_run["clip"] == run["clip"]
            assert empty_run["timing_offset_ms"] == 25
            assert len(empty_run["records"]) == 6, empty_run["records"]
            assert [record["object_index"] for record in empty_run["records"]] == list(range(6)), empty_run["records"]
            assert [record["time_ms"] for record in empty_run["records"]] == [0, 2000, 7000, 10000, 11000, 12000], empty_run["records"]
            assert [record["column"] for record in empty_run["records"]] == [0, 1, 0, 1, 0, 1], empty_run["records"]
            assert all(record["judgment"] == "miss" and record["error_ms"] is None for record in empty_run["records"]), empty_run["records"]
            page.locator("#judgement-analysis").click()
            page.wait_for_url("**/judgement-analysis/")
            empty_segments = page.locator("#phrase-summary .phrase-card")
            assert empty_segments.count() == 2
            for segment in empty_segments.all():
                summary = segment.inner_text()
                assert segment_count(summary, r"早击") == 0, summary
                assert segment_count(summary, r"晚击") == 0, summary
                assert segment_count(summary, r"样本数") == 0, summary
                assert segment_count(summary, r"漏击") == 3, summary
                segment.locator("summary.phrase-overview").click()
                assert "本段没有有效击打样本；漏击只计数，不记录命中偏差。" in segment.locator(".phrase-no-samples").inner_text()
                rows = segment.locator(".phrase-records .phrase-record")
                assert rows.count() == 3
                assert segment.locator(".phrase-record.miss").count() == 3
                assert all("无命中偏差" in row for row in rows.all_inner_texts())
            empty_markers = page.locator("#song-timeline .timeline-marker")
            empty_events = page.locator("#song-timeline .timeline-event")
            assert empty_markers.count() == empty_events.count() == 6
            assert page.locator("#song-timeline .timeline-marker.is-miss").count() == 6
            assert page.locator("#song-timeline .timeline-event.is-miss").count() == 6
            empty_labels = empty_events.all_inner_texts()
            assert all("漏击" in label and "无命中偏差" in label for label in empty_labels), empty_labels
            assert all(not re.search(r"(?:提前|滞后)\s+\d+\s*ms", label) for label in empty_labels), empty_labels
            assert not page_errors, f"浏览器脚本异常：{page_errors}"
            browser.close()

        print("真实游戏冒烟通过：两个固定乐段各记录真实提前、滞后与漏击；时间轴可定位；空输入新局清空旧数据且只显示漏击。")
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
