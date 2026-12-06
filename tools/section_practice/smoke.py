#!/usr/bin/env python3
"""真实浏览器冒烟：三轮练习片段、键盘判定及保存恢复。"""
from __future__ import annotations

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

os.environ["PLAYWRIGHT_BROWSERS_PATH"] = str(Path(os.environ.get("TMPDIR", "/tmp")) / "venv" / "browsers")

from playwright.sync_api import sync_playwright

ROOT = Path(__file__).resolve().parents[2]
CHART = ROOT / "tools/section_practice/fixtures/loop-study.osu"
KEYS = "sdkl"
RATE = 1.15
START_MS = 0
END_MS = 10_000


def free_port() -> int:
    with socket.socket() as listener:
        listener.bind(("127.0.0.1", 0))
        return listener.getsockname()[1]


def clip_notes() -> tuple[list[tuple[int, int]], int]:
    section = ""
    raw: list[tuple[int, int]] = []
    for line in CHART.read_text(encoding="utf-8").splitlines():
        line = line.strip()
        if line.startswith("[") and line.endswith("]"):
            section = line
        elif section == "[HitObjects]" and line:
            parts = line.split(",")
            raw.append((int(parts[2]), min(3, int(parts[0]) * 4 // 512)))
    origin = min(time_ms for time_ms, _ in raw)
    selected = [(time_ms - origin, lane) for time_ms, lane in raw if START_MS <= time_ms - origin < END_MS]
    return selected, len(raw)


def set_range(page, value: int) -> None:
    page.locator("#timeline-position").evaluate(
        "(input, value) => { input.value = String(value); input.dispatchEvent(new Event('input', {bubbles:true})); input.dispatchEvent(new Event('change', {bubbles:true})); }",
        value,
    )


def wait_until(when: float) -> None:
    while True:
        remaining = when - time.perf_counter()
        if remaining <= 0:
            return
        time.sleep(min(remaining, 0.005))


def play_clip(page, notes: list[tuple[int, int]], round_start: float, rate: float) -> None:
    # The player has a 3 s visual count-in. One animation frame initializes its clock.
    for note_ms, lane in notes:
        due = round_start + (3000 + note_ms + 16) / rate / 1000
        wait_until(due)
        page.keyboard.press(KEYS[lane])


def wait_for_round(page, number: int, clip_note_count: int) -> None:
    page.wait_for_function(
        "number => document.querySelector('#round-number').textContent.includes(`第 ${number} 轮`)",
        arg=number,
        timeout=30_000,
    )
    stats = page.locator("#round-stats").inner_text()
    assert f"{clip_note_count} 个音符" in stats, f"第 {number} 轮统计没有限制在所选片段：{stats}"
    assert "准确率" in stats and "漏键" in stats and "最高" in stats, stats
    match = re.match(r"([\d.]+)%", stats)
    assert match, f"第 {number} 轮没有显示准确率：{stats}"
    accuracy = float(match.group(1))
    assert accuracy > 0, f"第 {number} 轮没有有效按键判定：{stats}"


def main() -> None:
    notes, chart_count = clip_notes()
    expected_count = len(notes)
    assert expected_count > 0 and expected_count < chart_count

    port = free_port()
    records_dir = tempfile.TemporaryDirectory(prefix="section-practice-records-")
    environment = os.environ.copy()
    environment["MANIAFORGE_RECORDS_FILE"] = str(Path(records_dir.name) / "personal-records.json")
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
                with urlopen(base + "section-practice/fixtures/loop-study.osu", timeout=1):
                    break
            except (OSError, URLError):
                time.sleep(0.05)
        else:
            raise RuntimeError("练习播放器服务未能启动")

        page_errors: list[str] = []
        with sync_playwright() as playwright:
            browser = playwright.chromium.launch(headless=True)
            page = browser.new_page()
            page.set_default_timeout(10_000)
            page.on("pageerror", lambda error: page_errors.append(str(error)))
            page.goto(base, wait_until="domcontentloaded")
            page.wait_for_function("document.querySelector('#chart-title').textContent.includes('Loop Study')")
            page.locator("#ghost-select").select_option("target")
            page.wait_for_function("!document.querySelector('#start-button').disabled")
            page.wait_for_function("document.querySelector('#chart-audio').readyState >= 1", timeout=8_000)
            audio = page.locator("#chart-audio")
            assert audio.evaluate("audio => audio.currentSrc.includes('loop-study.wav')")
            assert audio.evaluate("audio => Math.abs(audio.duration - 24) < 0.1")

            set_range(page, START_MS)
            page.locator("#mark-a").click()
            set_range(page, END_MS)
            page.locator("#mark-b").click()
            assert page.locator("#point-a").inner_text() == "A 00:00.0"
            assert page.locator("#point-b").inner_text() == "B 00:10.0"
            page.locator("#rate").evaluate(
                "(input, value) => { input.value = String(value); input.dispatchEvent(new Event('input', {bubbles:true})); }",
                RATE,
            )
            page.locator("#clip-name").fill("冒烟十秒片段")
            page.locator("#save-clip").click()
            page.locator("#saved-clips option").filter(has_text="冒烟十秒片段").wait_for(state="attached")
            assert page.locator("#loop-enabled").is_checked()

            rate = float(page.locator("#rate").input_value())
            assert rate == RATE, f"练习速度没有设置为 {RATE}×：{rate}"
            page.locator("#start-button").click()
            first_start = time.perf_counter()
            play_clip(page, notes, first_start, rate)
            wait_for_round(page, 1, expected_count)

            for number in (2, 3):
                page.wait_for_function(
                    "number => document.querySelector('#race-state').textContent.includes(`第 ${number} 轮 · 倒计时`)",
                    arg=number,
                    timeout=10_000,
                )
                round_start = time.perf_counter()
                play_clip(page, notes, round_start, rate)
                wait_for_round(page, number, expected_count)
                if number == 2:
                    assert "较上一轮" in page.locator("#round-delta").inner_text()

            page.locator("#exit-loop").click()
            page.wait_for_function("!document.querySelector('#start-button').disabled", timeout=3_000)
            page.reload(wait_until="domcontentloaded")
            page.wait_for_function("document.querySelector('#chart-title').textContent.includes('Loop Study')")
            page.wait_for_function("document.querySelector('#point-a').textContent === 'A 00:00.0'")
            assert page.locator("#point-b").inner_text() == "B 00:10.0"
            assert float(page.locator("#rate").input_value()) == RATE

            # 改动当前选择后，再从已保存入口显式打开，核对谱面关联数据恢复。
            set_range(page, 12_000)
            page.locator("#mark-a").click()
            set_range(page, 22_000)
            page.locator("#mark-b").click()
            page.locator("#rate").evaluate(
                "input => { input.value = '0.70'; input.dispatchEvent(new Event('input', {bubbles:true})); }"
            )
            saved = page.locator("#saved-clips")
            saved.select_option(label="冒烟十秒片段 · 00:00.0–00:10.0 · 1.15×")
            page.locator("#load-saved-clip").click()
            assert page.locator("#point-a").inner_text() == "A 00:00.0"
            assert page.locator("#point-b").inner_text() == "B 00:10.0"
            assert float(page.locator("#rate").input_value()) == RATE
            assert page.locator("#clip-name").input_value() == "冒烟十秒片段"
            assert not page_errors, f"浏览器脚本异常：{page_errors}"
            browser.close()

        print(f"真实播放器冒烟通过：片段内 {expected_count}/{chart_count} 个音符，实际键盘输入完成 3 轮，速度 {RATE:.2f}×，音频和保存恢复正常。")
    finally:
        server.terminate()
        try:
            server.wait(timeout=5)
        except subprocess.TimeoutExpired:
            server.kill()
            server.wait(timeout=5)
        records_dir.cleanup()


if __name__ == "__main__":
    main()
