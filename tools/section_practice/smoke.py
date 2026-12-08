#!/usr/bin/env python3
"""真实浏览器冒烟：变速、长按、暂停恢复、重练和选段循环。"""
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
CHART = ROOT / "tools/section_practice/fixtures/loop-study.osu"
KEYS = "sdkl"
RATES = (0.5, 0.75, 0.9, 1.0)
START_MS = 12_000
END_MS = 13_000


def free_port() -> int:
    with socket.socket() as listener:
        listener.bind(("127.0.0.1", 0))
        return listener.getsockname()[1]


def clip_notes() -> tuple[list[tuple[int, int, int]], int]:
    section = ""
    raw: list[tuple[int, int, int]] = []
    for line in CHART.read_text(encoding="utf-8").splitlines():
        line = line.strip()
        if line.startswith("[") and line.endswith("]"):
            section = line
        elif section == "[HitObjects]" and line:
            parts = line.split(",")
            time_ms = int(parts[2])
            end_ms = int(parts[5].split(":", 1)[0]) if int(parts[3]) & 128 else time_ms
            raw.append((time_ms, min(3, int(parts[0]) * 4 // 512), end_ms))
    origin = min(time_ms for time_ms, _, _ in raw)
    selected = [(time_ms - origin, lane, end_ms - origin) for time_ms, lane, end_ms in raw if START_MS <= time_ms - origin < END_MS]
    return selected, len(raw)


def set_range(page, value: int) -> None:
    page.locator("#timeline-position").evaluate(
        "(input, value) => { input.value = String(value); input.dispatchEvent(new Event('input', {bubbles:true})); input.dispatchEvent(new Event('change', {bubbles:true})); }",
        value,
    )


def play_clip(page, notes: list[tuple[int, int, int]], rate: float) -> None:
    actions: list[tuple[float, int, str, str]] = []
    for note_ms, lane, end_ms in notes:
        due_down = note_ms
        actions.append((due_down, 1, KEYS[lane], "down"))
        release_ms = end_ms if end_ms > note_ms else note_ms + 1
        due_up = release_ms
        actions.append((due_up, 0, KEYS[lane], "up"))
    actions.sort()
    first_due = actions[0][0]
    first_group_end = next((index for index, action in enumerate(actions) if action[0] > first_due + 0.005), len(actions))

    def wait_for_audio_time(target_ms: float) -> None:
        try:
            page.wait_for_function(
                "target => { const audio = document.querySelector('#chart-audio'); "
                "return !audio.paused && !audio.muted && audio.currentTime * 1000 >= target; }",
                arg=target_ms + 10,
                polling=5,
                timeout=10_000,
            )
        except Exception as error:
            audio_state = page.locator("#chart-audio").evaluate("audio => ({paused: audio.paused, muted: audio.muted, time: audio.currentTime, rate: audio.playbackRate})")
            raise AssertionError(f"等待音乐到达谱面 {target_ms:.0f}ms 超时：{audio_state}；{page.locator('#race-state').inner_text()}") from error

    for due, _, key, action in actions[:first_group_end]:
        wait_for_audio_time(due)
        if action == "down":
            page.keyboard.down(key)
        else:
            page.keyboard.up(key)
    before = page.locator("#chart-audio").evaluate("audio => audio.currentTime")
    wall_before = time.perf_counter()
    time.sleep(0.25)
    after = page.locator("#chart-audio").evaluate("audio => audio.currentTime")
    wall_elapsed = time.perf_counter() - wall_before
    assert abs((after - before) - wall_elapsed * rate) < 0.12, (
        f"音乐速度与所选倍速不符：{rate}×，0.25 秒内从 {before:.3f} 跳到 {after:.3f} 秒，"
        f"墙钟经过 {wall_elapsed:.3f} 秒，"
        f"paused={page.locator('#chart-audio').evaluate('audio => audio.paused')}，"
        f"状态={page.locator('#race-state').inner_text()}"
    )
    position = page.locator("#position-readout").inner_text()
    match = re.search(r"播放位置 (\d+):(\d+)\.(\d)", position)
    assert match, f"无法读取谱面位置：{position}"
    chart_ms = (int(match.group(1)) * 60 + int(match.group(2))) * 1000 + int(match.group(3)) * 100
    assert abs(chart_ms - after * 1000) < 180, f"音乐与谱面时钟不同步：{after:.3f} 秒，{position}"
    for due, _, key, action in actions[first_group_end:]:
        wait_for_audio_time(due)
        if action == "down":
            page.keyboard.down(key)
        else:
            page.keyboard.up(key)


def wait_for_round(page, number: int, clip_note_count: int) -> None:
    page.wait_for_function(
        "number => document.querySelector('#round-number').textContent.includes(`第 ${number} 轮`)",
        arg=number,
        timeout=20_000,
    )
    stats = page.locator("#round-stats").inner_text()
    assert f"{clip_note_count} 个音符" in stats, f"第 {number} 轮统计没有限制在所选片段：{stats}"
    assert "准确率" in stats and "漏键" in stats and "最高" in stats, stats
    match = re.search(r"([\d.]+)% 准确率", stats)
    assert match, f"第 {number} 轮没有显示准确率：{stats}"
    accuracy = float(match.group(1))
    assert accuracy > 0, f"第 {number} 轮没有有效按键判定：{stats}"
    assert "0 次漏键" in stats, f"第 {number} 轮的短谱点按或长按尾判定未完成：{stats}"


def main() -> None:
    notes, chart_count = clip_notes()
    expected_count = len(notes)
    assert expected_count > 0 and expected_count < chart_count
    hold_count = sum(end_ms > note_ms for note_ms, _, end_ms in notes)
    assert hold_count == 1, f"CC0 选段应包含 1 个长按，实际为 {hold_count} 个"

    port = free_port()
    temporary = tempfile.TemporaryDirectory(prefix="maniaforge-practice-")
    records_path = Path(temporary.name) / "records.json"
    server_env = os.environ.copy()
    server_env["MANIAFORGE_RECORDS_FILE"] = str(records_path)
    server_env["MANIAFORGE_SETTINGS_PATH"] = str(Path(temporary.name) / "settings.json")
    server = subprocess.Popen(
        [sys.executable, str(ROOT / "tools/ghost_race/serve.py"), "--host", "127.0.0.1", "--port", str(port)],
        cwd=ROOT,
        env=server_env,
        stdout=subprocess.DEVNULL,
        stderr=subprocess.DEVNULL,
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
            page.wait_for_function("document.querySelector('#chart-audio').readyState >= 4", timeout=8_000)
            audio = page.locator("#chart-audio")
            assert audio.evaluate("audio => audio.currentSrc.includes('loop-study.wav')")
            assert audio.evaluate("audio => Math.abs(audio.duration - 24) < 0.1")
            assert audio.evaluate("audio => 'preservesPitch' in audio"), "Chromium should expose HTMLMediaElement.preservesPitch"
            audio.evaluate("audio => { audio.preservesPitch = false; }")

            set_range(page, START_MS)
            page.locator("#mark-a").click()
            set_range(page, END_MS)
            page.locator("#mark-b").click()
            assert page.locator("#point-a").inner_text() == "A 00:12.0"
            assert page.locator("#point-b").inner_text() == "B 00:13.0"
            page.locator("#rate").select_option("0.5")
            page.locator("#clip-name").fill("冒烟长按片段")
            page.locator("#save-clip").click()
            page.locator("#saved-clips option").filter(has_text="冒烟长按片段").wait_for(state="attached")
            assert page.locator("#loop-enabled").is_checked()

            round_number = 1
            page.locator("#start-button").click()
            page.wait_for_function("document.querySelector('#race-state').textContent.includes('练习中')", timeout=10_000)
            assert audio.evaluate("audio => audio.preservesPitch"), "练习开始时播放器应重新启用保调"
            try:
                page.wait_for_function("document.querySelector('#position-readout').textContent !== '播放位置 00:12.0'", timeout=5_000)
            except Exception as error:
                audio_state = audio.evaluate("audio => ({paused: audio.paused, muted: audio.muted, seeking: audio.seeking, time: audio.currentTime, rate: audio.playbackRate})")
                raise AssertionError(f"练习开始后播放位置未推进：{audio_state}，{page.locator('#race-state').inner_text()}，{page.locator('#position-readout').inner_text()}，{page.locator('#progress-label').inner_text()}") from error
            page.locator("#pause-button").click()
            paused_audio_time = page.locator("#chart-audio").evaluate("audio => audio.currentTime")
            paused_position = page.locator("#position-readout").inner_text()
            time.sleep(0.12)
            assert page.locator("#chart-audio").evaluate("audio => audio.paused"), "暂停后音频仍在播放"
            assert abs(page.locator("#chart-audio").evaluate("audio => audio.currentTime") - paused_audio_time) < 0.03
            assert page.locator("#position-readout").inner_text() == paused_position, "暂停后谱面时钟仍在推进"
            page.locator("#pause-button").click()
            page.wait_for_function("!document.querySelector('#chart-audio').paused")
            page.locator("#restart-button").click()
            round_number += 1
            assert float(page.locator("#rate").input_value()) == RATES[0]
            play_clip(page, notes, RATES[0])
            wait_for_round(page, round_number, expected_count)
            assert "练习成绩 · 0.50×" in page.locator("#round-stats").inner_text()
            assert abs(page.locator("#chart-audio").evaluate("audio => audio.playbackRate") - RATES[0]) < 0.001

            for _ in range(2):
                round_number += 1
                page.wait_for_function(
                    "number => document.querySelector('#race-state').textContent.includes(`第 ${number} 轮 · 倒计时`)",
                    arg=round_number,
                    timeout=10_000,
                )
                play_clip(page, notes, RATES[0])
                wait_for_round(page, round_number, expected_count)
                if round_number == 3:
                    assert "较上一轮" in page.locator("#round-delta").inner_text()

            page.locator("#exit-loop").click()
            page.wait_for_function("!document.querySelector('#start-button').disabled", timeout=3_000)
            page.locator("#loop-enabled").uncheck()
            for next_rate in RATES[1:]:
                page.locator("#rate").select_option(str(next_rate))
                page.locator("#start-button").click()
                round_number += 1
                play_clip(page, notes, next_rate)
                wait_for_round(page, round_number, expected_count)
                assert float(page.locator("#chart-audio").evaluate("audio => audio.playbackRate")) == next_rate

            deadline = time.monotonic() + 5
            while time.monotonic() < deadline:
                if records_path.exists() and len(json.loads(records_path.read_text(encoding="utf-8"))) == round_number - 1:
                    break
                time.sleep(0.02)
            records = json.loads(records_path.read_text(encoding="utf-8"))
            assert len(records) == round_number - 1, f"本地记录轮数错误：{len(records)}"
            assert all(record.get("practice") is True for record in records), "练习成绩缺少隔离标记"
            assert {record["rate"] for record in records} == set(RATES)

            page.reload(wait_until="domcontentloaded")
            page.wait_for_function("document.querySelector('#chart-title').textContent.includes('Loop Study')")
            page.wait_for_function("document.querySelector('#point-a').textContent === 'A 00:12.0'")
            assert page.locator("#point-b").inner_text() == "B 00:13.0"
            assert float(page.locator("#rate").input_value()) == RATES[0]

            # 改动当前选择后，再从已保存入口显式打开，核对谱面关联数据恢复。
            set_range(page, 15_000)
            page.locator("#mark-a").click()
            set_range(page, 16_000)
            page.locator("#mark-b").click()
            page.locator("#rate").select_option("0.9")
            saved = page.locator("#saved-clips")
            saved.select_option(label="冒烟长按片段 · 00:12.0–00:13.0 · 0.50×")
            page.locator("#load-saved-clip").click()
            assert page.locator("#point-a").inner_text() == "A 00:12.0"
            assert page.locator("#point-b").inner_text() == "B 00:13.0"
            assert float(page.locator("#rate").input_value()) == RATES[0]
            assert page.locator("#clip-name").input_value() == "冒烟长按片段"
            assert not page_errors, f"浏览器脚本异常：{page_errors}"
            browser.close()

        print(f"真实播放器冒烟通过：片段内 {expected_count}/{chart_count} 个音符（含 {hold_count} 个长按），长按尾判定、暂停恢复、重新开始和选段循环均通过，速度 {', '.join(f'{rate:.2f}×' for rate in RATES)}，练习成绩已隔离保存。")
        server.terminate()
        try:
            server.wait(timeout=5)
        except subprocess.TimeoutExpired:
            server.kill()
            server.wait(timeout=5)
        temporary.cleanup()
    except BaseException:
        server.terminate()
        try:
            server.wait(timeout=5)
        except subprocess.TimeoutExpired:
            server.kill()
            server.wait(timeout=5)
        temporary.cleanup()
        raise


if __name__ == "__main__":
    main()
