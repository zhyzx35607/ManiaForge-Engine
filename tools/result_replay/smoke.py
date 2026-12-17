#!/usr/bin/env python3
"""通过真实歌库与浏览器，完成结算后同曲重玩并返回选歌页。"""
from __future__ import annotations

import json
import os
import shutil
import socket
import subprocess
import sys
import tempfile
import time
import urllib.request
from pathlib import Path

os.environ.setdefault("PLAYWRIGHT_BROWSERS_PATH", str(Path(os.environ.get("TMPDIR", "/tmp")) / "venv" / "browsers"))

from playwright.sync_api import expect, sync_playwright


ROOT = Path(__file__).resolve().parents[2]
LIBRARY = ROOT / "tools/song_library"
PLAYER_SERVER = ROOT / "tools/ghost_race/serve.py"
CHART_FILE = LIBRARY / "fixtures/loop-study/loop-study.osu"
START_MS = 11_250
END_MS = 13_000
RATE = "0.9"
KEYS = "sdkl"


def free_port() -> int:
    with socket.socket() as listener:
        listener.bind(("127.0.0.1", 0))
        return listener.getsockname()[1]


def start_server(script: Path, port: int, env: dict[str, str], *args: str, ready: str) -> subprocess.Popen:
    process = subprocess.Popen(
        [sys.executable, str(script), "--port", str(port), *args],
        cwd=ROOT,
        env=env,
        stdout=subprocess.DEVNULL,
        stderr=subprocess.DEVNULL,
    )
    deadline = time.monotonic() + 10
    while time.monotonic() < deadline:
        if process.poll() is not None:
            raise RuntimeError(f"{script.name} 启动失败：退出码 {process.returncode}")
        try:
            with urllib.request.urlopen(f"http://127.0.0.1:{port}{ready}", timeout=1):
                return process
        except OSError:
            time.sleep(0.1)
    stop_server(process)
    raise RuntimeError(f"{script.name} 未能就绪")


def stop_server(process: subprocess.Popen | None) -> None:
    if process is None or process.poll() is not None:
        return
    process.terminate()
    try:
        process.wait(timeout=5)
    except subprocess.TimeoutExpired:
        process.kill()
        process.wait(timeout=5)


def selected_notes() -> list[tuple[int, int, int]]:
    section = ""
    selected = []
    for raw_line in CHART_FILE.read_text(encoding="utf-8").splitlines():
        line = raw_line.strip()
        if line.startswith("[") and line.endswith("]"):
            section = line
        elif section == "[HitObjects]" and line:
            parts = line.split(",")
            time_ms = int(parts[2])
            if START_MS <= time_ms < END_MS:
                lane = min(3, int(parts[0]) * 4 // 512)
                end_ms = int(parts[5].split(":", 1)[0]) if int(parts[3]) & 128 else time_ms
                selected.append((time_ms, lane, end_ms))
    if len(selected) != 2:
        raise AssertionError(f"真实短谱片段应有 2 个音符，实际 {len(selected)}")
    return selected


def arm_inputs(page, notes: list[tuple[int, int, int]]) -> None:
    actions = []
    for time_ms, lane, end_ms in notes:
        actions.append({"at_ms": max(0, time_ms - 70), "key": KEYS[lane], "action": "down"})
        actions.append({"at_ms": max(0, (end_ms if end_ms > time_ms else time_ms + 1) - 70), "key": KEYS[lane], "action": "up"})
    actions.sort(key=lambda item: item["at_ms"])
    page.evaluate("""actions => {
        const audio = document.querySelector('#chart-audio');
        let next = 0;
        let frame;
        let resolve;
        let reject;
        window.replaySmokeInputs = new Promise((done, fail) => { resolve = done; reject = fail; });
        const timeout = setTimeout(() => reject(new Error('真实谱面按键调度超时')), 10000);
        const tick = () => {
            if (!audio.paused && !audio.muted && !audio.seeking) {
                const now = audio.currentTime * 1000;
                while (next < actions.length && actions[next].at_ms <= now) {
                    const item = actions[next++];
                    document.dispatchEvent(new KeyboardEvent(item.action === 'down' ? 'keydown' : 'keyup', {
                        key: item.key, code: `Key${item.key.toUpperCase()}`, bubbles: true, cancelable: true,
                    }));
                }
            }
            if (next === actions.length) { clearTimeout(timeout); resolve(); }
            else frame = requestAnimationFrame(tick);
        };
        frame = requestAnimationFrame(tick);
    }""", actions)


def wait_round(page, round_number: int) -> None:
    page.wait_for_function(
        "n => document.querySelector('#round-number').textContent.includes(`第 ${n} 轮`)",
        arg=round_number,
        timeout=15_000,
    )
    stats = page.locator("#round-stats").inner_text()
    assert "2 个音符" in stats and "0 次漏键" in stats, f"第 {round_number} 轮没有得到有效判定：{stats}"
    assert "准确率" in stats, stats


def play_round(page, round_number: int) -> None:
    page.locator("#start-button").click()
    page.wait_for_function(
        "n => document.querySelector('#race-state').textContent === `第 ${n} 轮练习中`",
        arg=round_number,
        timeout=10_000,
    )
    page.wait_for_function(
        f"() => {{ const a = document.querySelector('#chart-audio'); return !a.paused && !a.muted && Math.abs(a.currentTime * 1000 - {START_MS}) < 180; }}",
        timeout=10_000,
    )
    arm_inputs(page, selected_notes())
    page.evaluate("() => window.replaySmokeInputs")
    wait_round(page, round_number)


def run_smoke() -> None:
    player = library = None
    with tempfile.TemporaryDirectory(prefix="maniaforge-result-replay-") as temporary:
        data = Path(temporary)
        song_root = data / "loop-study"
        shutil.copytree(LIBRARY / "fixtures/loop-study", song_root)
        library_file = data / "song-library.json"
        library_file.write_text(json.dumps({"version": 1, "roots": [str(song_root)]}), encoding="utf-8")
        records_file = data / "records.json"
        preexisting_record = {
            "schema_version": 1,
            "chart_id": "preexisting-user-record",
            "chart": {
                "title": "既有成绩保留测试",
                "artist": "隔离测试数据",
                "difficulty": "历史难度",
                "keys": 4,
                "objects": 1,
                "duration_ms": 1000,
            },
            "practice": False,
            "rate": 1.0,
            "score_mode": "maniaforge-practice-v1",
            "score": 98765,
            "accuracy": 0.99,
            "combo": 1,
            "played_at": "2024-01-02T03:04:05Z",
            "song_id": "preexisting-user-song",
            "chart_title": "既有成绩保留测试",
            "chart_artist": "隔离测试数据",
        }
        records_file.write_text(json.dumps([preexisting_record], ensure_ascii=False), encoding="utf-8")
        env = os.environ.copy()
        env.update({
            "MANIAFORGE_SONG_LIBRARY_FILE": str(library_file),
            "MANIAFORGE_PLAYLISTS_FILE": str(data / "playlists.json"),
            "MANIAFORGE_SETTINGS_PATH": str(data / "settings.json"),
            "MANIAFORGE_RECORDS_FILE": str(records_file),
            "MANIAFORGE_SCORE_HISTORY_FILE": str(records_file),
        })
        player_port = free_port()
        player_url = f"http://127.0.0.1:{player_port}/"
        player = start_server(PLAYER_SERVER, player_port, env, ready="/")
        try:
            library_port = free_port()
            library_url = f"http://127.0.0.1:{library_port}/"
            library = start_server(
                LIBRARY / "serve.py", library_port, env, "--player-url", player_url, ready="/api/library"
            )
            page_errors: list[str] = []
            with sync_playwright() as playwright:
                browser = playwright.chromium.launch()
                try:
                    page = browser.new_page()
                    page.set_default_timeout(10_000)
                    page.on("pageerror", lambda error: page_errors.append(str(error)))
                    page.goto(library_url, wait_until="domcontentloaded")
                    expect(page.get_by_role("button", name="选择 Four Lanes，4 键")).to_be_visible()
                    page.get_by_role("button", name="选择 Four Lanes，4 键").click()
                    with page.expect_popup() as popup:
                        page.locator("#launch-button").click()
                    game = popup.value
                    game.set_default_timeout(10_000)
                    game.on("pageerror", lambda error: page_errors.append(str(error)))
                    game.wait_for_load_state("domcontentloaded")
                    game.wait_for_function("document.querySelector('#chart-title').textContent.endsWith('Loop Study')")
                    game.wait_for_function("document.querySelector('#chart-audio').readyState >= 4", timeout=10_000)
                    expect(game.locator("#chart-details")).to_contain_text("Four Lanes")
                    assert game.locator("#chart-audio").evaluate("audio => Math.abs(audio.duration - 24) < 0.1")

                    game.locator("#ghost-select").select_option("target")
                    game.locator("#rate").select_option(RATE)
                    game.locator("label.toggle").filter(has=game.locator("#loop-enabled")).click()
                    assert not game.locator("#loop-enabled").is_checked()
                    for value, marker in ((START_MS, "#mark-a"), (END_MS, "#mark-b")):
                        game.locator("#timeline-position").evaluate(
                            "(input, value) => { input.value = String(value); input.dispatchEvent(new Event('input', {bubbles:true})); input.dispatchEvent(new Event('change', {bubbles:true})); }",
                            value,
                        )
                        game.locator(marker).click()
                    expect(game.locator("#point-a")).to_have_text("A 00:11.2")
                    expect(game.locator("#point-b")).to_have_text("B 00:13.0")

                    play_round(game, 1)
                    assert game.locator("#retry-song").is_enabled(), "第一次结算没有启用“再来一次”"
                    original_title = game.locator("#chart-title").inner_text()
                    original_difficulty = game.locator("#chart-details").inner_text()
                    assert original_title.endswith("Loop Study") and original_difficulty.startswith("Four Lanes")

                    game.locator("#retry-song").click()
                    try:
                        game.wait_for_function("document.querySelector('#race-state').textContent.includes('第 1 轮') && !document.querySelector('#race-state').textContent.includes('完成')", timeout=10_000)
                    except Exception as error:
                        state = game.locator("#race-state").inner_text()
                        notice = game.locator("#notice").inner_text()
                        raise AssertionError(f"点击重玩后没有启动第二轮：状态={state!r}，提示={notice!r}，浏览器异常={page_errors}") from error
                    game.wait_for_function(
                        f"() => {{ const a = document.querySelector('#chart-audio'); return !a.paused && !a.muted && Math.abs(a.currentTime * 1000 - {START_MS}) < 180; }}",
                        timeout=10_000,
                    )
                    arm_inputs(game, selected_notes())
                    assert game.locator("#chart-title").inner_text() == original_title
                    assert game.locator("#chart-details").inner_text() == original_difficulty
                    assert game.locator("#rate").input_value() == RATE
                    assert game.locator("#point-a").inner_text() == "A 00:11.2"
                    assert game.locator("#point-b").inner_text() == "B 00:13.0"
                    assert not game.locator("#loop-enabled").is_checked()
                    game.evaluate("() => window.replaySmokeInputs")
                    wait_round(game, 1)
                    expect(game.locator("#return-library")).to_be_visible()
                    expect(game.locator("#return-library")).to_have_attribute("href", library_url)

                    deadline = time.monotonic() + 5
                    while time.monotonic() < deadline:
                        if records_file.exists() and len(json.loads(records_file.read_text(encoding="utf-8"))) == 3:
                            break
                        time.sleep(0.05)
                    records = json.loads(records_file.read_text(encoding="utf-8"))
                    assert len(records) == 3, f"既有成绩应保留，且重玩前后各追加一条：{len(records)}"
                    assert records[0] == preexisting_record, "既有成绩被覆盖或改写"
                    replay_records = records[1:]
                    assert all(record["chart"]["title"] == "Loop Study" for record in replay_records)
                    assert all(record["chart"]["difficulty"] == "Four Lanes" for record in replay_records)
                    assert all(record["rate"] == float(RATE) for record in replay_records)
                    assert replay_records[0]["played_at"] != replay_records[1]["played_at"]
                    assert all(record["accuracy"] > 0 for record in replay_records)

                    game.locator("#return-library").click()
                    game.wait_for_load_state("domcontentloaded")
                    expect(game.get_by_role("heading", name="Loop Study")).to_be_visible()
                    assert not page_errors, f"浏览器运行异常：{page_errors}"
                    browser.close()
                finally:
                    if browser.is_connected():
                        browser.close()
            print("真实谱面冒烟通过：从歌库启动 Loop Study / Four Lanes，以 0.90× 完成两轮同片段游玩；既有成绩保留、两条新成绩追加，并能返回选歌页。")
        finally:
            stop_server(library)
            stop_server(player)


if __name__ == "__main__":
    run_smoke()
