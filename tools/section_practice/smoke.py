#!/usr/bin/env python3
"""真实浏览器冒烟：变速、长按、暂停恢复、重练和选段循环。"""
from __future__ import annotations

import argparse
import hashlib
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
CHART_AUDIO = CHART.with_suffix(".wav")
KEYS = "sdkl"
RATES = (0.5, 0.75, 0.9, 1.0)
START_MS = 11_250
END_MS = 13_000
INPUT_LEAD_MS = 50


def free_port() -> int:
    with socket.socket() as listener:
        listener.bind(("127.0.0.1", 0))
        return listener.getsockname()[1]


def fixture_hashes() -> dict[str, str]:
    return {
        "chart": hashlib.sha256(CHART.read_bytes()).hexdigest(),
        "audio": hashlib.sha256(CHART_AUDIO.read_bytes()).hexdigest(),
    }


def assert_fixtures_unchanged(expected: dict[str, str]) -> dict[str, str]:
    actual = fixture_hashes()
    assert actual == expected, f"练习改写了原始谱面或音频：运行前 {expected}，运行后 {actual}"
    return actual


def assert_rate_display(page, rate: float) -> None:
    displayed = page.locator("#rate-output").evaluate("output => output.value || output.textContent.trim()")
    expected = f"{rate:.2f}×"
    assert displayed == expected, f"开始前速度展示错误：预期 {expected}，实际 {displayed}"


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


def assert_timeline_range(page, start_ms: int, end_ms: int) -> None:
    markers = page.locator("#timeline-track").evaluate("""track => {
        const duration = Number(document.querySelector('#timeline-position').max);
        return {
            duration,
            start: Number.parseFloat(track.style.getPropertyValue('--a')),
            end: Number.parseFloat(track.style.getPropertyValue('--b')),
        };
    }""")
    assert markers["duration"] > 0
    assert abs(markers["start"] - start_ms * 100 / markers["duration"]) < 0.1, markers
    assert abs(markers["end"] - end_ms * 100 / markers["duration"]) < 0.1, markers


def wait_for_playback_start(page, number: int) -> None:
    try:
        page.wait_for_function(
            "number => document.querySelector('#race-state').textContent === `第 ${number} 轮练习中`",
            arg=number,
            timeout=10_000,
        )
    except Exception as error:
        diagnostic = page.evaluate("""() => {
            const audio = document.querySelector('#chart-audio');
            return {
                round: document.querySelector('#round-number')?.textContent,
                raceState: document.querySelector('#race-state')?.textContent,
                notice: document.querySelector('#notice')?.textContent,
                startDisabled: document.querySelector('#start-button')?.disabled,
                rateDisabled: document.querySelector('#rate')?.disabled,
                audio: {
                    currentTime: audio.currentTime,
                    paused: audio.paused,
                    muted: audio.muted,
                    seeking: audio.seeking,
                    readyState: audio.readyState,
                    playbackRate: audio.playbackRate,
                },
            };
        }""")
        raise AssertionError(f"第 {number} 轮未进入练习状态：{diagnostic}") from error
    try:
        page.wait_for_function(
            "start => { const audio = document.querySelector('#chart-audio'); "
            "return !audio.paused && !audio.muted && !audio.seeking "
            "&& Math.abs(audio.currentTime * 1000 - start) < 180; }",
            arg=START_MS,
            polling=5,
            timeout=10_000,
        )
    except Exception as error:
        diagnostic = page.evaluate("""() => {
            const audio = document.querySelector('#chart-audio');
            return {
                round: document.querySelector('#round-number')?.textContent,
                raceState: document.querySelector('#race-state')?.textContent,
                notice: document.querySelector('#notice')?.textContent,
                audio: {
                    currentTime: audio.currentTime,
                    paused: audio.paused,
                    muted: audio.muted,
                    seeking: audio.seeking,
                    readyState: audio.readyState,
                    playbackRate: audio.playbackRate,
                },
            };
        }""")
        raise AssertionError(f"第 {number} 轮音频未从片段起点播放：{diagnostic}") from error


def arm_clip_inputs(page, notes: list[tuple[int, int, int]]) -> None:
    actions: list[tuple[float, int, str, str]] = []
    for note_ms, lane, end_ms in notes:
        due_down = note_ms
        actions.append((due_down, 1, KEYS[lane], "down"))
        release_ms = end_ms if end_ms > note_ms else note_ms + 1
        due_up = release_ms
        actions.append((due_up, 0, KEYS[lane], "up"))
    actions.sort()
    scheduled_actions = [
        {"at_ms": max(0, due - INPUT_LEAD_MS), "key": key, "action": action}
        for due, _, key, action in actions
    ]
    page.evaluate("""actions => {
        const audio = document.querySelector('#chart-audio');
        let next = 0;
        let frame = 0;
        let resolveClip;
        let rejectClip;
        window.practiceClipPromise = new Promise((resolve, reject) => {
            resolveClip = resolve;
            rejectClip = reject;
        });
        const timeout = setTimeout(() => {
            cancelAnimationFrame(frame);
            rejectClip(new Error(JSON.stringify({
                state: document.querySelector('#race-state')?.textContent || null,
                audio: {paused: audio.paused, muted: audio.muted, time: audio.currentTime, rate: audio.playbackRate},
                key_trace: window.practiceKeyTrace || [],
                remaining: actions.slice(next),
            })));
        }, 10_000);
        const dispatch = ({key, action}) => document.dispatchEvent(new KeyboardEvent(
            action === 'down' ? 'keydown' : 'keyup',
            {key, code: `Key${key.toUpperCase()}`, bubbles: true, cancelable: true},
        ));
        const tick = () => {
            if (!audio.paused && !audio.muted && !audio.seeking) {
                const audioMs = audio.currentTime * 1000;
                while (next < actions.length && actions[next].at_ms <= audioMs) dispatch(actions[next++]);
            }
            if (next === actions.length) {
                clearTimeout(timeout);
                resolveClip();
            } else {
                frame = requestAnimationFrame(tick);
            }
        };
        frame = requestAnimationFrame(tick);
    }""", scheduled_actions)


def verify_playback_clock(page, rate: float) -> None:
    page.wait_for_timeout(250)
    snapshot = page.evaluate("""() => {
        const audio = document.querySelector('#chart-audio');
        return {
            rate: audio.playbackRate,
            time: audio.currentTime,
            chartMs: Number(document.querySelector('#timeline-position').value),
            wallMs: performance.now(),
        };
    }""")
    selected_rate = snapshot["rate"]
    assert abs(selected_rate - rate) < 0.001, f"音乐播放速度未应用所选倍速：选择 {rate}×，实际 {selected_rate}×"
    page.wait_for_timeout(650)
    after = page.evaluate("""() => {
        const audio = document.querySelector('#chart-audio');
        return {
            time: audio.currentTime,
            chartMs: Number(document.querySelector('#timeline-position').value),
            wallMs: performance.now(),
        };
    }""")
    wall_delta_ms = after["wallMs"] - snapshot["wallMs"]
    audio_delta_ms = (after["time"] - snapshot["time"]) * 1000
    chart_delta_ms = after["chartMs"] - snapshot["chartMs"]
    assert wall_delta_ms >= 350, wall_delta_ms
    assert abs(audio_delta_ms - wall_delta_ms * rate) < 120, (
        f"音频未按所选速度推进：{rate}×，墙钟 {wall_delta_ms:.1f} ms，音频 {audio_delta_ms:.1f} ms"
    )
    assert abs(chart_delta_ms - audio_delta_ms) < 120, (
        f"谱面时钟与音频推进不同步：{rate}×，谱面 {chart_delta_ms:.1f} ms，音频 {audio_delta_ms:.1f} ms"
    )
    assert abs(after["chartMs"] - after["time"] * 1000) < 180, (
        f"音乐与谱面时钟位置不同步：{after['time']:.3f} 秒，谱面 {after['chartMs']:.0f} ms"
    )


def verify_pause_resume_clock(page, rate: float) -> None:
    page.locator("#pause-button").click()
    page.wait_for_function("document.querySelector('#chart-audio').paused && document.querySelector('#race-state').textContent === '已暂停'")
    paused = page.evaluate("""() => ({
        time: document.querySelector('#chart-audio').currentTime,
        chartMs: Number(document.querySelector('#timeline-position').value),
    })""")
    page.wait_for_timeout(250)
    still_paused = page.evaluate("""() => ({
        time: document.querySelector('#chart-audio').currentTime,
        chartMs: Number(document.querySelector('#timeline-position').value),
    })""")
    assert abs(still_paused["time"] - paused["time"]) < 0.03, "暂停后音频时间仍在推进"
    assert still_paused["chartMs"] == paused["chartMs"], "暂停后谱面时间仍在推进"
    page.locator("#pause-button").click()
    page.wait_for_function("!document.querySelector('#chart-audio').paused && document.querySelector('#race-state').textContent.endsWith('练习中')")
    resumed_rate = page.locator("#chart-audio").evaluate("audio => audio.playbackRate")
    assert abs(resumed_rate - rate) < 0.001, f"继续后速度改变：暂停前 {rate}×，继续后 {resumed_rate}×"


def play_clip(page, rate: float) -> None:
    snapshot = page.evaluate("""() => ({
        time: document.querySelector('#chart-audio').currentTime,
        chartMs: Number(document.querySelector('#timeline-position').value),
    })""")
    assert abs(snapshot["chartMs"] - snapshot["time"] * 1000) < 180, (
        f"音乐与谱面时钟位置不同步：{snapshot['time']:.3f} 秒，谱面 {snapshot['chartMs']:.0f} ms"
    )
    selected_rate = page.locator("#chart-audio").evaluate("audio => audio.playbackRate")
    assert abs(selected_rate - rate) < 0.001, f"音乐播放速度未应用所选倍速：选择 {rate}×，实际 {selected_rate}×"
    page.evaluate("() => window.practiceClipPromise")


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
    if accuracy <= 0 or "0 次漏键" not in stats:
        records = page.evaluate("""() => {
            const run = JSON.parse(sessionStorage.getItem('maniaforge.judgement-analysis.v1') || 'null');
            return run?.records.map(({time_ms, column, judgment, error_ms}) => ({time_ms, column, judgment, error_ms})) || [];
        }""")
        inputs = page.evaluate("window.practiceKeyTrace || []")
        if accuracy <= 0:
            raise AssertionError(f"第 {number} 轮没有有效按键判定：{stats}；逐键判定：{records}；按键轨迹：{inputs}")
        raise AssertionError(f"第 {number} 轮的短谱点按或长按尾判定未完成：{stats}；逐键判定：{records}；按键轨迹：{inputs}")


def verify_section_loop(browser, base: str) -> list[dict[str, float]]:
    page = browser.new_page()
    page.set_default_timeout(10_000)
    page_errors: list[str] = []
    page.on("pageerror", lambda error: page_errors.append(str(error)))
    page.add_init_script("""
        window.practiceLoopSeeks = [];
        const currentTime = Object.getOwnPropertyDescriptor(HTMLMediaElement.prototype, 'currentTime');
        Object.defineProperty(HTMLMediaElement.prototype, 'currentTime', {
            configurable: currentTime.configurable,
            enumerable: currentTime.enumerable,
            get() { return currentTime.get.call(this); },
            set(value) {
                if (this.id === 'chart-audio') {
                    window.practiceLoopSeeks.push({
                        fromMs: currentTime.get.call(this) * 1000,
                        toMs: Number(value) * 1000,
                        rate: this.playbackRate,
                        at: performance.now(),
                    });
                }
                currentTime.set.call(this, value);
            },
        });
    """)
    page.goto(base, wait_until="domcontentloaded")
    page.wait_for_function("document.querySelector('#chart-title').textContent.includes('Loop Study')")
    page.locator("#ghost-select").select_option("target")
    page.wait_for_function("!document.querySelector('#start-button').disabled")
    page.wait_for_function("document.querySelector('#chart-audio').readyState >= 4", timeout=8_000)

    set_range(page, START_MS)
    page.locator("#mark-a").click()
    set_range(page, END_MS)
    page.locator("#mark-b").click()
    assert page.locator("#point-a").inner_text() == "A 00:11.2"
    assert page.locator("#point-b").inner_text() == "B 00:13.0"
    assert_timeline_range(page, START_MS, END_MS)

    page.locator("#nudge-a-back").click()
    assert page.locator("#point-a").inner_text() == "A 00:11.1"
    page.locator("#nudge-a-forward").click()
    assert page.locator("#point-a").inner_text() == "A 00:11.2"
    page.locator("#nudge-b-back").click()
    assert page.locator("#point-b").inner_text() == "B 00:12.9"
    page.locator("#nudge-b-forward").click()
    assert page.locator("#point-b").inner_text() == "B 00:13.0"

    page.locator("#clear-clip").click()
    duration_ms = int(page.locator("#timeline-position").get_attribute("max"))
    assert page.locator("#point-a").inner_text() == "A 00:00.0"
    expected_b = f"B {duration_ms // 60_000:02d}:{(duration_ms % 60_000) // 1_000:02d}.{(duration_ms % 1_000) // 100}"
    assert page.locator("#point-b").inner_text() == expected_b
    assert not page.locator("#loop-enabled").is_checked(), "清除片段后应关闭循环"
    assert_timeline_range(page, 0, duration_ms)

    set_range(page, START_MS)
    page.locator("#mark-a").click()
    set_range(page, END_MS)
    page.locator("#mark-b").click()
    assert_timeline_range(page, START_MS, END_MS)

    for round_number, practice_rate in enumerate(RATES, start=1):
        page.locator("#rate").select_option(format(practice_rate, "g"))
        assert_rate_display(page, practice_rate)
        page.locator("#start-button").click()
        wait_for_playback_start(page, round_number)
        actual_rate = page.locator("#chart-audio").evaluate("audio => audio.playbackRate")
        assert abs(actual_rate - practice_rate) < 0.001, (practice_rate, actual_rate)
        page.wait_for_function(
            "number => document.querySelector('#race-state').textContent === `第 ${number} 轮完成`",
            arg=round_number,
            timeout=12_000,
        )
        assert f"练习成绩 · {practice_rate:.2f}×" in page.locator("#round-stats").inner_text()

    page.locator("#rate").select_option("0.75")
    assert_rate_display(page, 0.75)
    page.locator("label.toggle").filter(has=page.locator("#loop-enabled")).click()
    page.locator("#start-button").click()
    wait_for_playback_start(page, len(RATES) + 1)
    page.evaluate("window.practiceLoopSeeks = []")
    page.wait_for_function("""() => window.practiceLoopSeeks.filter(seek =>
        seek.fromMs >= 12_300 && Math.abs(seek.toMs - 11_250) < 180
    ).length >= 2""", polling=10, timeout=20_000)
    loopbacks = page.evaluate("""() => window.practiceLoopSeeks.filter(seek =>
        seek.fromMs >= 12_300 && Math.abs(seek.toMs - 11_250) < 180
    )""")
    assert all(abs(seek["rate"] - 0.75) < 0.001 for seek in loopbacks), loopbacks
    loop_intervals = [
        later["at"] - earlier["at"]
        for earlier, later in zip(loopbacks, loopbacks[1:])
    ]
    assert loop_intervals and max(loop_intervals) < 6_000, (
        f"0.75× 循环回跳间隔过长，未形成连续片段播放：{loop_intervals}ms"
    )
    assert not page_errors, f"循环播放页面脚本异常：{page_errors}"
    page.close()
    return loopbacks


def run_loop_only() -> None:
    original_fixture_hashes = fixture_hashes()
    port = free_port()
    temporary = tempfile.TemporaryDirectory(prefix="maniaforge-loop-practice-")
    server_env = os.environ.copy()
    server_env["MANIAFORGE_RECORDS_FILE"] = str(Path(temporary.name) / "records.json")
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

        with sync_playwright() as playwright:
            browser = playwright.chromium.launch(headless=True)
            try:
                loopbacks = verify_section_loop(browser, base)
            finally:
                browser.close()

        loop_evidence = [
            {
                "from_ms": round(seek["fromMs"], 1),
                "to_ms": round(seek["toMs"], 1),
                "rate": seek["rate"],
                "interval_ms": round(loopbacks[index]["at"] - loopbacks[index - 1]["at"], 1) if index else None,
            }
            for index, seek in enumerate(loopbacks)
        ]
        unchanged_fixture_hashes = assert_fixtures_unchanged(original_fixture_hashes)
        print(f"Chromium 循环练习验证通过：A=00:11.2、B=00:13.0；端点各 100 ms 前后微调通过；清除后恢复全谱且关闭循环；速度档位 {', '.join(f'{rate:.2f}×' for rate in RATES)} 均完成一轮；0.75× 循环回跳已观测。")
        print(f"循环回跳证据：{json.dumps(loop_evidence, ensure_ascii=False, separators=(',', ':'))}")
        print(f"原谱与音频 SHA-256（运行前后相同）：谱面 {unchanged_fixture_hashes['chart']}；音频 {unchanged_fixture_hashes['audio']}")
    finally:
        server.terminate()
        try:
            server.wait(timeout=5)
        except subprocess.TimeoutExpired:
            server.kill()
            server.wait(timeout=5)
        temporary.cleanup()


def main() -> None:
    parser = argparse.ArgumentParser(description="真实浏览器冒烟：变速、长按、暂停恢复、重练和选段循环。")
    parser.add_argument("--loop-only", action="store_true", help="仅运行真实 Chromium A/B 范围与循环回跳验证")
    arguments = parser.parse_args()
    if arguments.loop_only:
        run_loop_only()
        return

    original_fixture_hashes = fixture_hashes()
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

            seeded_standard_record: dict | None = None

            def preserve_standard_record(route) -> None:
                nonlocal seeded_standard_record
                if seeded_standard_record is None:
                    play = route.request.post_data_json["play"]
                    seeded_standard_record = {
                        **play,
                        "practice": False,
                        "rate": 1,
                        "score_mode": "maniaforge-standard-v1",
                        "player": {**play["player"], "score": 12345, "accuracy": 0.5, "combo": 1},
                    }
                    records_path.write_text(
                        json.dumps([seeded_standard_record], ensure_ascii=False, indent=2) + "\n",
                        encoding="utf-8",
                    )
                route.continue_()

            page.route("**/api/results", preserve_standard_record)
            page.add_init_script("""
                window.practiceKeyTrace = [];
                document.addEventListener('keydown', event => {
                    const audio = document.querySelector('#chart-audio');
                    window.practiceKeyTrace.push([event.key, 'down', audio?.currentTime * 1000]);
                }, true);
                document.addEventListener('keyup', event => {
                    const audio = document.querySelector('#chart-audio');
                    window.practiceKeyTrace.push([event.key, 'up', audio?.currentTime * 1000]);
                }, true);
            """)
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
            assert page.locator("#point-a").inner_text() == "A 00:11.2"
            assert page.locator("#point-b").inner_text() == "B 00:13.0"
            page.locator("#rate").select_option("0.5")
            page.locator("#clip-name").fill("冒烟长按片段")
            page.locator("#save-clip").click()
            page.locator("#saved-clips option").filter(has_text="冒烟长按片段").wait_for(state="attached")
            assert page.locator("#loop-enabled").is_checked()
            page.locator("label.toggle").filter(has=page.locator("#loop-enabled")).click()
            assert not page.locator("#loop-enabled").is_checked()
            assert page.locator("#exit-loop").evaluate("button => button.disabled")

            round_number = 1
            assert_rate_display(page, RATES[0])
            page.locator("#chart-audio").evaluate("""audio => {
                window.pausedDuringAudioSeek = false;
                audio.addEventListener('seeking', () => {
                    window.pausedDuringAudioSeek = true;
                    document.querySelector('#pause-button').click();
                }, { once: true });
            }""")
            page.locator("#start-button").click()
            page.wait_for_function("window.pausedDuringAudioSeek && !document.querySelector('#chart-audio').seeking", timeout=10_000)
            assert page.locator("#race-state").inner_text() == "已暂停", "音频重锚定期间暂停未生效"
            assert audio.evaluate("audio => audio.preservesPitch"), "练习开始时播放器应重新启用保调"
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
            assert_rate_display(page, RATES[0])
            assert not page.locator("#loop-enabled").is_checked()
            wait_for_playback_start(page, round_number)
            verify_playback_clock(page, RATES[0])
            verify_pause_resume_clock(page, RATES[0])
            arm_clip_inputs(page, notes)
            play_clip(page, RATES[0])
            wait_for_round(page, round_number, expected_count)
            assert "练习成绩 · 0.50×" in page.locator("#round-stats").inner_text()
            assert abs(page.locator("#chart-audio").evaluate("audio => audio.playbackRate") - RATES[0]) < 0.001
            assert page.locator("#rate").evaluate("select => !select.disabled"), (
                f"第 {round_number} 轮结束后速度仍不可选：状态={page.locator('#race-state').inner_text()}，"
                f"循环={page.locator('#loop-enabled').is_checked()}，退出循环可用={page.locator('#exit-loop').evaluate('button => !button.disabled')}"
            )

            for next_rate in RATES[1:]:
                page.locator("#rate").select_option(format(next_rate, "g"))
                assert_rate_display(page, next_rate)
                page.locator("#start-button").click()
                round_number += 1
                wait_for_playback_start(page, round_number)
                arm_clip_inputs(page, notes)
                play_clip(page, next_rate)
                wait_for_round(page, round_number, expected_count)
                assert float(page.locator("#chart-audio").evaluate("audio => audio.playbackRate")) == next_rate

            finished_song = page.locator("#chart-title").inner_text()
            finished_difficulty = page.locator("#chart-details").inner_text()
            finished_rate = float(page.locator("#rate").input_value())
            finished_range = (page.locator("#point-a").inner_text(), page.locator("#point-b").inner_text())
            # The player includes the chart artist in the title when metadata
            # provides one ("ManiaForge — Loop Study").  Keep the smoke
            # assertion tied to the chart title while allowing that prefix.
            assert finished_song.endswith("Loop Study"), finished_song
            assert finished_difficulty.startswith("Four Lanes"), finished_difficulty
            assert page.locator("#retry-song").evaluate("button => !button.disabled"), "结算后没有启用“再来一次”入口"

            page.locator("#retry-song").click()
            round_number = 1
            assert page.locator("#chart-title").inner_text() == finished_song
            assert page.locator("#chart-details").inner_text() == finished_difficulty
            assert float(page.locator("#rate").input_value()) == finished_rate
            assert (page.locator("#point-a").inner_text(), page.locator("#point-b").inner_text()) == finished_range
            assert not page.locator("#loop-enabled").is_checked(), "再来一次应作为独立一轮运行"
            wait_for_playback_start(page, round_number)
            arm_clip_inputs(page, notes)
            play_clip(page, finished_rate)
            wait_for_round(page, round_number, expected_count)
            assert page.locator("#retry-song").evaluate("button => !button.disabled"), "重玩后没有正常出现第二次结算"
            assert page.locator("#export-json").evaluate("button => !button.disabled"), "重玩结算没有生成可导出的成绩"

            expected_record_count = len(RATES) + 2
            deadline = time.monotonic() + 5
            while time.monotonic() < deadline:
                if records_path.exists() and len(json.loads(records_path.read_text(encoding="utf-8"))) == expected_record_count:
                    break
                time.sleep(0.02)
            records = json.loads(records_path.read_text(encoding="utf-8"))
            assert len(records) == expected_record_count, f"本地记录轮数错误：{len(records)}"
            practice_records = [record for record in records if record.get("practice") is True]
            ordinary_records = [record for record in records if record.get("practice") is not True]
            assert len(practice_records) == len(RATES) + 1, f"练习成绩轮数错误：{len(practice_records)}"
            assert {record["rate"] for record in practice_records} == set(RATES)
            assert len(ordinary_records) == 1, f"普通成绩未被保留：{len(ordinary_records)}"
            ordinary_record = ordinary_records[0]
            assert ordinary_record["practice"] is False
            assert ordinary_record["score_mode"] == "maniaforge-standard-v1"
            assert ordinary_record["score"] == 12345
            assert ordinary_record["chart_id"] == practice_records[0]["chart_id"], "普通与练习成绩没有验证同一谱面隔离"
            replay_record = practice_records[-1]
            assert replay_record["chart"]["title"] == "Loop Study"
            assert replay_record["chart"]["difficulty"] == "Four Lanes"
            assert replay_record["rate"] == finished_rate

            page.reload(wait_until="domcontentloaded")
            page.wait_for_function("document.querySelector('#chart-title').textContent.includes('Loop Study')")
            page.wait_for_function("document.querySelector('#point-a').textContent === 'A 00:11.2'")
            assert page.locator("#point-b").inner_text() == "B 00:13.0"
            assert float(page.locator("#rate").input_value()) == RATES[0]

            # 改动当前选择后，再从已保存入口显式打开，核对谱面关联数据恢复。
            set_range(page, 15_000)
            page.locator("#mark-a").click()
            set_range(page, 16_000)
            page.locator("#mark-b").click()
            page.locator("#rate").select_option("0.9")
            saved = page.locator("#saved-clips")
            saved.select_option(label="冒烟长按片段 · 00:11.2–00:13.0 · 0.50×")
            page.locator("#load-saved-clip").click()
            assert page.locator("#point-a").inner_text() == "A 00:11.2"
            assert page.locator("#point-b").inner_text() == "B 00:13.0"
            assert float(page.locator("#rate").input_value()) == RATES[0]
            assert page.locator("#clip-name").input_value() == "冒烟长按片段"
            assert not page_errors, f"浏览器脚本异常：{page_errors}"
            loopbacks = verify_section_loop(browser, base)
            browser.close()

        unchanged_fixture_hashes = assert_fixtures_unchanged(original_fixture_hashes)
        loop_evidence = [
            {
                "from_ms": round(seek["fromMs"], 1),
                "to_ms": round(seek["toMs"], 1),
                "rate": seek["rate"],
                "interval_ms": round(loopbacks[index]["at"] - loopbacks[index - 1]["at"], 1) if index else None,
            }
            for index, seek in enumerate(loopbacks)
        ]
        chart_sha256 = hashlib.sha256(CHART.read_bytes()).hexdigest()
        audio_sha256 = hashlib.sha256(CHART.with_suffix(".wav").read_bytes()).hexdigest()
        print(f"真实播放器冒烟通过：片段内 {expected_count}/{chart_count} 个音符（含 {hold_count} 个长按），开始前速度展示、长按尾判定、暂停恢复、重新开始、片段保存恢复及“再来一次”同曲同难度复跑均通过，速度 {', '.join(f'{rate:.2f}×' for rate in RATES)}；普通成绩与 {len(practice_records)} 条练习成绩按同谱面隔离保存；A/B 范围四向微调与清除恢复全谱均通过。")
        print(f"循环回跳证据：{json.dumps(loop_evidence, ensure_ascii=False, separators=(',', ':'))}")
        print(f"原谱与音频 SHA-256（运行前后相同）：谱面 {unchanged_fixture_hashes['chart']}；音频 {unchanged_fixture_hashes['audio']}")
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
