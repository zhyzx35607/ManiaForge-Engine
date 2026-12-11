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
START_MS = 11_250
END_MS = 13_000
INPUT_LEAD_MS = 70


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
        state = page.evaluate("""() => ({
            race: document.querySelector('#race-state')?.textContent,
            startDisabled: document.querySelector('#start-button')?.disabled,
            pauseDisabled: document.querySelector('#pause-button')?.disabled,
            pauseText: document.querySelector('#pause-button')?.textContent,
            restartDisabled: document.querySelector('#restart-button')?.disabled,
            audio: (() => { const audio = document.querySelector('#chart-audio'); return {paused:audio.paused, muted:audio.muted, seeking:audio.seeking, time:audio.currentTime, readyState:audio.readyState, rate:audio.playbackRate}; })(),
            title: document.querySelector('#chart-title')?.textContent,
            notice: document.querySelector('#notice')?.textContent,
            buttons: [...document.querySelectorAll('button')].map(button => [button.id, button.disabled, button.textContent]),
            trace: window.practiceAudioTrace || [],
            media: (window.practiceMediaSamples || []).slice(-20),
        })""")
        raise AssertionError(f"playback state timeout: {state}; {error}") from error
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
        state = page.evaluate("""() => ({race: document.querySelector('#race-state')?.textContent,
            startDisabled: document.querySelector('#start-button')?.disabled,
            pauseDisabled: document.querySelector('#pause-button')?.disabled,
            pauseText: document.querySelector('#pause-button')?.textContent,
            audio: (() => { const a=document.querySelector('#chart-audio'); return {paused:a.paused,muted:a.muted,seeking:a.seeking,time:a.currentTime,readyState:a.readyState,networkState:a.networkState,rate:a.playbackRate}; })(),
            notice: document.querySelector('#notice')?.textContent,
            trace: window.practiceAudioTrace || [],
            media: (window.practiceMediaSamples || []).slice(-20)})""")
        raise AssertionError(f"audio start timeout: {state}; {error}") from error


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
                audio: {
                    paused: audio.paused, muted: audio.muted, seeking: audio.seeking,
                    readyState: audio.readyState, networkState: audio.networkState,
                    time: audio.currentTime, rate: audio.playbackRate,
                    buffered: Array.from({length: audio.buffered.length}, (_, i) => [audio.buffered.start(i), audio.buffered.end(i)]),
                    trace: window.practiceAudioTrace || [],
                },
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


def play_clip(page, rate: float) -> None:
    selected_rate = page.locator("#chart-audio").evaluate("audio => audio.playbackRate")
    assert abs(selected_rate - rate) < 0.001, f"音乐播放速度未应用所选倍速：选择 {rate}×，实际 {selected_rate}×"
    after = page.locator("#chart-audio").evaluate("audio => audio.currentTime")
    position = page.locator("#position-readout").inner_text()
    match = re.search(r"播放位置 (\d+):(\d+)\.(\d)", position)
    assert match, f"无法读取谱面位置：{position}"
    chart_ms = (int(match.group(1)) * 60 + int(match.group(2))) * 1000 + int(match.group(3)) * 100
    assert abs(chart_ms - after * 1000) < 180, f"音乐与谱面时钟不同步：{after:.3f} 秒，{position}"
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
        media = page.evaluate("({events: window.practiceAudioTrace || [], samples: window.practiceMediaSamples || []})")
        if accuracy <= 0:
            raise AssertionError(f"第 {number} 轮没有有效按键判定：{stats}；逐键判定：{records}；按键轨迹：{inputs}；媒体轨迹：{media}")
        raise AssertionError(f"第 {number} 轮的短谱点按或长按尾判定未完成：{stats}；逐键判定：{records}；按键轨迹：{inputs}")


def verify_section_loop(browser, base: str) -> int:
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
    assert page.locator("#point-a").inner_text() == "A 00:00.0"
    assert page.locator("#point-b").inner_text() == "B 00:24.0"
    assert not page.locator("#loop-enabled").is_checked(), "清除片段后应关闭循环"
    assert_timeline_range(page, 0, 24_000)

    set_range(page, START_MS)
    page.locator("#mark-a").click()
    set_range(page, END_MS)
    page.locator("#mark-b").click()
    assert_timeline_range(page, START_MS, END_MS)
    page.locator("#rate").select_option("0.75")
    page.locator("#loop-enabled").check()
    page.locator("#start-button").click()
    wait_for_playback_start(page, 1)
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
    assert loop_intervals and max(loop_intervals) < 4_000, (
        f"0.75× 循环回跳间隔过长，未形成连续片段播放：{loop_intervals}ms"
    )
    assert not page_errors, f"循环播放页面脚本异常：{page_errors}"
    page.close()
    return len(loopbacks)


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
            page.add_init_script("""
                window.practiceKeyTrace = [];
                window.practiceAudioTrace = [];
                document.addEventListener('DOMContentLoaded', () => {
                    const audio = document.querySelector('#chart-audio');
                    for (const type of ['seeking', 'seeked', 'play', 'playing', 'pause', 'waiting', 'stalled', 'timeupdate', 'canplay', 'error']) {
                        audio.addEventListener(type, event => window.practiceAudioTrace.push({
                            type: event.type, time: audio.currentTime, paused: audio.paused,
                            muted: audio.muted, seeking: audio.seeking, readyState: audio.readyState,
                        networkState: audio.networkState, ended: audio.ended,
                        }));
                    }
                window.practiceMediaSamples = [];
                setInterval(() => window.practiceMediaSamples.push({
                    at: performance.now(), time: audio.currentTime, paused: audio.paused,
                    muted: audio.muted, seeking: audio.seeking, readyState: audio.readyState,
                    networkState: audio.networkState, ended: audio.ended,
                }), 100);
                });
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
            page.locator("#chart-audio").evaluate("""audio => {
                window.pausedDuringAudioSeek = false;
                audio.addEventListener('seeking', () => {
                    window.pausedDuringAudioSeek = true;
                    document.querySelector('#pause-button').click();
                }, { once: true });
            }""")
            page.locator("#start-button").click()
            try:
                page.wait_for_function("window.pausedDuringAudioSeek && !document.querySelector('#chart-audio').seeking", timeout=10_000)
            except Exception as error:
                diagnostic = page.evaluate("""() => {
                    const audio = document.querySelector('#chart-audio');
                    return {
                        state: document.querySelector('#race-state')?.textContent,
                        audio: {
                            paused: audio.paused, muted: audio.muted, seeking: audio.seeking,
                            readyState: audio.readyState, networkState: audio.networkState,
                            ended: audio.ended, currentTime: audio.currentTime,
                        },
                        events: window.practiceAudioTrace || [],
                        samples: window.practiceMediaSamples || [],
                    };
                }""")
                raise AssertionError(f"重锚定期间暂停等待失败：{diagnostic}") from error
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
            arm_clip_inputs(page, notes)
            page.locator("#restart-button").click()
            round_number += 1
            assert float(page.locator("#rate").input_value()) == RATES[0]
            assert not page.locator("#loop-enabled").is_checked()
            wait_for_playback_start(page, round_number)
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
                arm_clip_inputs(page, notes)
                page.locator("#start-button").click()
                round_number += 1
                wait_for_playback_start(page, round_number)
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

            arm_clip_inputs(page, notes)
            page.locator("#retry-song").click()
            round_number += 1
            assert page.locator("#chart-title").inner_text() == finished_song
            assert page.locator("#chart-details").inner_text() == finished_difficulty
            assert float(page.locator("#rate").input_value()) == finished_rate
            assert (page.locator("#point-a").inner_text(), page.locator("#point-b").inner_text()) == finished_range
            assert not page.locator("#loop-enabled").is_checked(), "再来一次应作为独立一轮运行"
            wait_for_playback_start(page, round_number)
            play_clip(page, finished_rate)
            wait_for_round(page, round_number, expected_count)
            assert page.locator("#retry-song").evaluate("button => !button.disabled"), "重玩后没有正常出现第二次结算"
            assert page.locator("#export-json").evaluate("button => !button.disabled"), "重玩结算没有生成可导出的成绩"

            deadline = time.monotonic() + 5
            while time.monotonic() < deadline:
                if records_path.exists() and len(json.loads(records_path.read_text(encoding="utf-8"))) == round_number - 1:
                    break
                time.sleep(0.02)
            records = json.loads(records_path.read_text(encoding="utf-8"))
            assert len(records) == round_number - 1, f"本地记录轮数错误：{len(records)}"
            assert all(record.get("practice") is True for record in records), "练习成绩缺少隔离标记"
            assert {record["rate"] for record in records} == set(RATES)
            replay_record = records[-1]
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

        print(f"真实播放器冒烟通过：片段内 {expected_count}/{chart_count} 个音符（含 {hold_count} 个长按），长按尾判定、暂停恢复、重新开始、片段保存恢复及“再来一次”同曲同难度复跑均通过，速度 {', '.join(f'{rate:.2f}×' for rate in RATES)}；新片段控制完成四向微调、清除恢复全谱，并以 0.75× 连续自动回跳 {loopbacks} 次。")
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
