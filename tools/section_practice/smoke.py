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
import traceback
from contextlib import contextmanager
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
INPUT_LEAD_MS = 110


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


def save_page_evidence(page, artifacts: Path, name: str, errors: list[dict]) -> None:
    evidence: dict = {"url": page.url}
    try:
        evidence.update(page.evaluate("""() => {
            const audio = document.querySelector('#chart-audio');
            return {
                state: document.querySelector('#race-state')?.textContent,
                stats: document.querySelector('#round-stats')?.textContent,
                starts: window.practiceStarts || [],
                playback: window.practicePlayback || null,
                rounds: window.practiceRoundResults || [],
                keys: window.practiceKeyTrace || [],
                loopSeeks: window.practiceLoopSeeks || [],
                audio: audio ? {timeMs: audio.currentTime * 1000, paused: audio.paused,
                    muted: audio.muted, seeking: audio.seeking, rate: audio.playbackRate,
                    readyState: audio.readyState} : null,
            };
        }"""))
        page.screenshot(path=str(artifacts / f"{name}.png"), full_page=True, timeout=10_000)
    except Exception as error:
        errors.append({"type": "evidence", "page": name, "message": str(error)})
    evidence["browser_errors"] = list(errors)
    (artifacts / f"{name}.json").write_text(json.dumps(evidence, ensure_ascii=False, indent=2), encoding="utf-8")


@contextmanager
def evidence_browser(artifacts: Path, errors: list[dict]):
    with sync_playwright() as playwright:
        browser = playwright.chromium.launch(headless=True)
        context = browser.new_context()
        context.set_default_timeout(10_000)
        context.set_default_navigation_timeout(30_000)

        def watch_page(page) -> None:
            page.on("pageerror", lambda error: errors.append({"type": "pageerror", "url": page.url, "message": str(error)}))
            page.on("console", lambda message: errors.append({"type": "console.error", "url": page.url, "message": message.text}) if message.type == "error" else None)
            page.on("response", lambda response: errors.append({"type": "http5xx", "url": response.url, "status": response.status}) if response.status >= 500 else None)

        context.on("page", watch_page)
        try:
            yield context
        finally:
            try:
                for index, page in enumerate(context.pages, start=1):
                    save_page_evidence(page, artifacts, f"page-{index}", errors)
            finally:
                browser.close()


def arm_playback(page, number: int, notes: list[tuple[int, int, int]] | None = None) -> None:
    actions: list[tuple[float, int, str, str]] = []
    for note_ms, lane, end_ms in notes or []:
        actions.append((note_ms, 1, KEYS[lane], "down"))
        release_ms = end_ms if end_ms > note_ms else note_ms + 1
        actions.append((release_ms, 0, KEYS[lane], "up"))
    actions.sort()
    scheduled_actions = [
        {"at_ms": max(0, due - INPUT_LEAD_MS), "key": key, "action": action}
        for due, _, key, action in actions
    ]
    page.evaluate("""({number, startMs, actions}) => {
        const audio = document.querySelector('#chart-audio');
        window.practicePlaybackCleanup?.();
        const exactState = `第 ${number} 轮练习中`;
        let frame = 0;
        let next = 0;
        let timeout = 0;
        const read = source => ({
            source,
            at: performance.now(),
            state: document.querySelector('#race-state')?.textContent || null,
            timeMs: audio.currentTime * 1000,
            paused: audio.paused,
            muted: audio.muted,
            seeking: audio.seeking,
            readyState: audio.readyState,
            rate: audio.playbackRate,
            position: document.querySelector('#position-readout')?.textContent || null,
        });
        const playback = window.practicePlayback = {
            round: number, firstActive: null, start: null, seek: {},
            inputDone: actions.length === 0, error: null,
        };
        const fail = reason => {
            playback.error = {reason, current: read('timeout'), remaining: actions.slice(next)};
            cancelAnimationFrame(frame);
        };
        const observe = source => {
            const sample = read(source);
            if (source === 'seeking' || source === 'seeked') playback.seek[source] = sample;
            if (sample.state === exactState && !sample.paused && !sample.muted && !sample.seeking) {
                playback.firstActive ||= sample;
                if (!playback.start && Math.abs(sample.timeMs - startMs) < 180) {
                    playback.start = sample;
                    (window.practiceStarts ||= []).push({round: number, ...sample});
                    clearTimeout(timeout);
                    if (actions.length) timeout = setTimeout(() => fail('按键派发超过起播后 10 秒'), 10_000);
                }
            }
            return sample;
        };
        const handlers = ['seeking', 'seeked', 'playing', 'volumechange', 'pause'].map(name => {
            const listener = () => observe(name);
            audio.addEventListener(name, listener);
            return [name, listener];
        });
        const dispatch = ({key, action}) => {
            document.dispatchEvent(new KeyboardEvent(action === 'down' ? 'keydown' : 'keyup', {
                key,
                code: `Key${key.toUpperCase()}`,
                bubbles: true,
                cancelable: true,
            }));
        };
        const tick = () => {
            const sample = observe('frame');
            if (playback.start && sample.state === exactState && !sample.paused && !sample.muted && !sample.seeking) {
                while (next < actions.length && actions[next].at_ms <= sample.timeMs) dispatch(actions[next++]);
                playback.inputDone = next === actions.length;
            }
            if (playback.start && playback.inputDone) {
                clearTimeout(timeout);
            } else {
                frame = requestAnimationFrame(tick);
            }
        };
        timeout = setTimeout(() => fail('未捕获满足条件的真实起播'), 10_000);
        window.practicePlaybackCleanup = () => {
            cancelAnimationFrame(frame);
            clearTimeout(timeout);
            handlers.forEach(([name, listener]) => audio.removeEventListener(name, listener));
        };
        frame = requestAnimationFrame(tick);
    }""", {"number": number, "startMs": START_MS, "actions": scheduled_actions})


def wait_for_playback_start(page, number: int) -> dict:
    try:
        page.wait_for_function("""number => {
            const playback = window.practicePlayback;
            return playback?.round === number && (playback.start || playback.error);
        }""", arg=number, timeout=10_000)
    except Exception as error:
        diagnostic = page.evaluate("""() => ({
            currentState: document.querySelector('#race-state')?.textContent,
            playback: window.practicePlayback,
            audio: (() => {
                const audio = document.querySelector('#chart-audio');
                return {timeMs: audio.currentTime * 1000, paused: audio.paused, muted: audio.muted,
                    seeking: audio.seeking, readyState: audio.readyState, rate: audio.playbackRate};
            })(),
        })""")
        raise AssertionError(f"第 {number} 轮未持久捕获真实起播：{diagnostic}") from error
    playback = page.evaluate("window.practicePlayback")
    assert playback["round"] == number, playback
    assert not playback["error"], f"第 {number} 轮真实起播失败：{playback}"
    snapshot = playback["start"]
    assert snapshot["state"] == f"第 {number} 轮练习中", snapshot
    assert not snapshot["paused"] and not snapshot["muted"] and not snapshot["seeking"], snapshot
    assert abs(snapshot["timeMs"] - START_MS) < 180, f"第 {number} 轮起播偏离片段起点：{snapshot}"
    return snapshot


def play_clip(page, rate: float) -> None:
    snapshot = page.evaluate("window.practicePlayback.start")
    selected_rate = snapshot["rate"]
    assert abs(selected_rate - rate) < 0.001, f"音乐播放速度未应用所选倍速：选择 {rate}×，实际 {selected_rate}×"
    after = snapshot["timeMs"] / 1000
    position = snapshot["position"]
    match = re.search(r"播放位置 (\d+):(\d+)\.(\d)", position)
    assert match, f"无法读取谱面位置：{position}"
    chart_ms = (int(match.group(1)) * 60 + int(match.group(2))) * 1000 + int(match.group(3)) * 100
    assert abs(chart_ms - snapshot["timeMs"]) < 180, f"音乐与谱面时钟不同步：{after:.3f} 秒，{position}"
    try:
        page.wait_for_function("window.practicePlayback.inputDone || window.practicePlayback.error", timeout=10_000)
    except Exception as error:
        raise AssertionError(f"自动派键未结束：{page.evaluate('window.practicePlayback')}") from error
    playback = page.evaluate("window.practicePlayback")
    assert not playback["error"], f"第 {playback['round']} 轮自动派键失败：{playback}"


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
    page.evaluate("""({number, stats}) => {
        (window.practiceRoundResults ||= []).push({round: number, stats, start: window.practicePlayback.start});
    }""", {"number": number, "stats": stats})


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
        arm_playback(page, round_number)
        page.locator("#start-button").click()
        snapshot = wait_for_playback_start(page, round_number)
        actual_rate = snapshot["rate"]
        assert abs(actual_rate - practice_rate) < 0.001, (practice_rate, actual_rate)
        page.wait_for_function(
            "number => document.querySelector('#race-state').textContent === `第 ${number} 轮完成`",
            arg=round_number,
            timeout=12_000,
        )
        assert f"练习成绩 · {practice_rate:.2f}×" in page.locator("#round-stats").inner_text()
        page.evaluate("""number => {
            (window.practiceRoundResults ||= []).push({round: number,
                stats: document.querySelector('#round-stats').textContent, start: window.practicePlayback.start});
        }""", round_number)

    page.locator("#rate").select_option("0.75")
    page.locator("label.toggle").filter(has=page.locator("#loop-enabled")).click()
    arm_playback(page, len(RATES) + 1)
    loop_seek_start_index = page.evaluate("window.practiceLoopSeeks.length")
    page.locator("#start-button").click()
    wait_for_playback_start(page, len(RATES) + 1)
    page.wait_for_function("""startIndex => window.practiceLoopSeeks.slice(startIndex).filter(seek =>
        seek.fromMs >= 12_300 && Math.abs(seek.toMs - 11_250) < 180
    ).length >= 2""", arg=loop_seek_start_index, polling=10, timeout=20_000)
    loopbacks = page.evaluate("""startIndex => window.practiceLoopSeeks.slice(startIndex).filter(seek =>
        seek.fromMs >= 12_300 && Math.abs(seek.toMs - 11_250) < 180
    )""", loop_seek_start_index)
    assert all(abs(seek["rate"] - 0.75) < 0.001 for seek in loopbacks), loopbacks
    loop_intervals = [
        later["at"] - earlier["at"]
        for earlier, later in zip(loopbacks, loopbacks[1:])
    ]
    assert loop_intervals and max(loop_intervals) < 6_000, (
        f"0.75× 循环回跳间隔过长，未形成连续片段播放：{loop_intervals}ms"
    )
    assert not page_errors, f"循环播放页面脚本异常：{page_errors}"
    return loopbacks


def run_loop_only(artifacts: Path, errors: list[dict]) -> None:
    port = free_port()
    temporary = tempfile.TemporaryDirectory(prefix="maniaforge-loop-practice-")
    server_env = os.environ.copy()
    server_env["MANIAFORGE_RECORDS_FILE"] = str(Path(temporary.name) / "records.json")
    server_env["MANIAFORGE_SETTINGS_PATH"] = str(Path(temporary.name) / "settings.json")
    server_log = (artifacts / "server.log").open("w", encoding="utf-8")
    server = subprocess.Popen(
        [sys.executable, str(ROOT / "tools/ghost_race/serve.py"), "--host", "127.0.0.1", "--port", str(port)],
        cwd=ROOT,
        env=server_env,
        stdout=server_log,
        stderr=subprocess.STDOUT,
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

        with evidence_browser(artifacts, errors) as browser:
            loopbacks = verify_section_loop(browser, base)
        assert not errors, f"浏览器错误或证据采集异常：{errors}"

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
        print(f"Chromium 循环练习验证通过：A=00:11.2、B=00:13.0；端点各 100 ms 前后微调通过；清除后恢复全谱且关闭循环；速度档位 {', '.join(f'{rate:.2f}×' for rate in RATES)} 均完成一轮；0.75× 循环回跳已观测。")
        print(f"循环回跳证据：{json.dumps(loop_evidence, ensure_ascii=False, separators=(',', ':'))}")
        print(f"谱面 SHA-256：{chart_sha256}；音频 SHA-256：{audio_sha256}")
    finally:
        server.terminate()
        try:
            server.wait(timeout=5)
        except subprocess.TimeoutExpired:
            server.kill()
            server.wait(timeout=5)
        temporary.cleanup()
        server_log.close()


def run_full(artifacts: Path, errors: list[dict]) -> None:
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
    server_log = (artifacts / "server.log").open("w", encoding="utf-8")
    server = subprocess.Popen(
        [sys.executable, str(ROOT / "tools/ghost_race/serve.py"), "--host", "127.0.0.1", "--port", str(port)],
        cwd=ROOT,
        env=server_env,
        stdout=server_log,
        stderr=subprocess.STDOUT,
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
        with evidence_browser(artifacts, errors) as browser:
            page = browser.new_page()
            page.set_default_timeout(10_000)
            page.on("pageerror", lambda error: page_errors.append(str(error)))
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
            page.locator("#chart-audio").evaluate("""audio => {
                window.pausedDuringAudioSeek = false;
                audio.addEventListener('seeking', () => {
                    window.pausedDuringAudioSeek = true;
                    document.querySelector('#pause-button').click();
                }, { once: true });
            }""")
            arm_playback(page, round_number)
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
            wait_for_playback_start(page, round_number)
            round_number += 1
            arm_playback(page, round_number, notes)
            page.locator("#restart-button").click()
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
                round_number += 1
                arm_playback(page, round_number, notes)
                page.locator("#start-button").click()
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

            round_number = 1
            arm_playback(page, round_number, notes)
            page.locator("#retry-song").click()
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

            expected_record_count = len(RATES) + 1
            deadline = time.monotonic() + 5
            while time.monotonic() < deadline:
                if records_path.exists() and len(json.loads(records_path.read_text(encoding="utf-8"))) == expected_record_count:
                    break
                time.sleep(0.02)
            records = json.loads(records_path.read_text(encoding="utf-8"))
            assert len(records) == expected_record_count, f"本地记录轮数错误：{len(records)}"
            assert all(record.get("practice") is True for record in records), "练习成绩缺少隔离标记"
            assert {record["rate"] for record in records} == set(RATES)
            replay_record = records[-1]
            assert replay_record["chart"]["title"] == "Loop Study"
            assert replay_record["chart"]["difficulty"] == "Four Lanes"
            assert replay_record["rate"] == finished_rate

            save_page_evidence(page, artifacts, "completed-rounds", errors)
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
        assert not errors, f"浏览器错误或证据采集异常：{errors}"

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
        print(f"真实播放器冒烟通过：片段内 {expected_count}/{chart_count} 个音符（含 {hold_count} 个长按），长按尾判定、暂停恢复、重新开始、片段保存恢复及“再来一次”同曲同难度复跑均通过，速度 {', '.join(f'{rate:.2f}×' for rate in RATES)}；A/B 范围四向微调与清除恢复全谱均通过。")
        print(f"循环回跳证据：{json.dumps(loop_evidence, ensure_ascii=False, separators=(',', ':'))}")
        print(f"谱面 SHA-256：{chart_sha256}；音频 SHA-256：{audio_sha256}")
    finally:
        server.terminate()
        try:
            server.wait(timeout=5)
        except subprocess.TimeoutExpired:
            server.kill()
            server.wait(timeout=5)
        if records_path.exists():
            (artifacts / "records.json").write_bytes(records_path.read_bytes())
        temporary.cleanup()
        server_log.close()


def main() -> None:
    parser = argparse.ArgumentParser(description="真实浏览器冒烟：变速、长按、暂停恢复、重练和选段循环。")
    parser.add_argument("--loop-only", action="store_true", help="仅运行真实 Chromium A/B 范围与循环回跳验证")
    parser.add_argument("--artifacts-dir", type=Path, help="保留服务日志、截图和 JSON 证据的目录（默认在系统临时目录新建）")
    arguments = parser.parse_args()
    artifacts = arguments.artifacts_dir or Path(tempfile.mkdtemp(prefix="maniaforge-practice-evidence-"))
    artifacts = artifacts.resolve()
    artifacts.mkdir(parents=True, exist_ok=True)
    print(f"本次验证证据目录：{artifacts}", flush=True)
    errors: list[dict] = []
    result = {
        "status": "failed", "loop_only": arguments.loop_only,
        "chart_sha256": hashlib.sha256(CHART.read_bytes()).hexdigest(),
        "audio_sha256": hashlib.sha256(CHART.with_suffix(".wav").read_bytes()).hexdigest(),
        "browser_errors": errors,
    }
    try:
        if arguments.loop_only:
            run_loop_only(artifacts, errors)
        else:
            run_full(artifacts, errors)
        result["status"] = "passed"
    except BaseException:
        result["traceback"] = traceback.format_exc()
        raise
    finally:
        (artifacts / "result.json").write_text(json.dumps(result, ensure_ascii=False, indent=2), encoding="utf-8")


if __name__ == "__main__":
    main()
