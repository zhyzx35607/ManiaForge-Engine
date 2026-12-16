#!/usr/bin/env python3
"""实际完成示例歌曲，验证成绩保存、刷新、筛选及最高分曲线。"""
from __future__ import annotations

import json
import os
import shutil
import sys
import tempfile
from datetime import datetime, timedelta
from pathlib import Path
from urllib.parse import parse_qs, urlsplit

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT))

from playwright.sync_api import TimeoutError as PlaywrightTimeoutError, expect, sync_playwright
from tools.result_replay.smoke import free_port, start_server, stop_server


LIBRARY = ROOT / "tools/song_library"


def chart_notes(path: Path) -> list[tuple[int, int, int]]:
    notes = []
    section = ""
    for raw in path.read_text(encoding="utf-8").splitlines():
        line = raw.strip()
        if line.startswith("["):
            section = line
        elif section == "[HitObjects]" and line:
            parts = line.split(",")
            at_ms = int(parts[2])
            tail = int(parts[5].split(":", 1)[0]) if int(parts[3]) & 128 else at_ms + 1
            notes.append((at_ms, min(3, int(parts[0]) * 4 // 512), tail))
    assert notes, "真实谱面没有可游玩的音符"
    return notes


def arm_inputs(page, notes: list[tuple[int, int, int]]) -> None:
    actions = []
    for at_ms, lane, tail_ms in notes:
        for when, action in ((at_ms, "keydown"), (tail_ms, "keyup")):
            actions.append({"at": max(20, when - 70), "key": "sdkl"[lane], "action": action})
    actions.sort(key=lambda action: action["at"])
    page.evaluate("""actions => {
        const audio = document.querySelector('#chart-audio');
        let next = 0;
        const tick = () => {
            if (!audio.paused && !audio.muted && !audio.seeking) {
                while (next < actions.length && actions[next].at <= audio.currentTime * 1000) {
                    const item = actions[next++];
                    document.dispatchEvent(new KeyboardEvent(item.action, {
                        key: item.key, code: `Key${item.key.toUpperCase()}`,
                        bubbles: true, cancelable: true
                    }));
                }
            }
            if (next < actions.length) requestAnimationFrame(tick);
        };
        requestAnimationFrame(tick);
    }""", actions)


def launch_song(library, difficulty: str, errors: list[str]):
    library.get_by_role("button", name=f"选择 {difficulty}，4 键").click()
    with library.expect_popup() as popup:
        library.locator("#launch-button").click()
    game = popup.value
    game.set_default_timeout(10_000)
    game.on("pageerror", lambda error: errors.append(str(error)))
    game.wait_for_function("document.querySelector('#chart-audio').readyState >= 4")
    expect(game.locator("#chart-details")).to_contain_text(difficulty)
    game.locator("#ghost-select").select_option("target")
    if game.locator("#loop-enabled").is_checked():
        game.locator("label.toggle").filter(has=game.locator("#loop-enabled")).click()
    game.locator("#timeline-position").evaluate("""input => {
        input.value = input.max;
        input.dispatchEvent(new Event('input', {bubbles: true}));
        input.dispatchEvent(new Event('change', {bubbles: true}));
    }""")
    game.locator("#mark-b").click()
    expect(game.locator("#point-a")).to_have_text("A 00:00.0")
    return game


def play_song(game, notes: list[tuple[int, int, int]], round_number: int) -> dict:
    arm_inputs(game, notes)
    try:
        with game.expect_response(lambda response: response.url.endswith("/api/results") and response.request.method == "POST", timeout=40_000) as saved:
            game.locator("#start-button").click()
            game.wait_for_function(
                "n => document.querySelector('#race-state').textContent === `第 ${n} 轮完成`",
                arg=round_number, timeout=40_000,
            )
    except PlaywrightTimeoutError as error:
        diagnostics = game.evaluate("""() => {
            const audio = document.querySelector('#chart-audio');
            return {
                state: document.querySelector('#race-state').textContent,
                stats: document.querySelector('#round-stats').textContent,
                notice: document.querySelector('#notice').textContent,
                startDisabled: document.querySelector('#start-button').disabled,
                audio: {
                    currentTime: audio.currentTime,
                    duration: audio.duration,
                    paused: audio.paused,
                    muted: audio.muted,
                    seeking: audio.seeking,
                    readyState: audio.readyState,
                },
            };
        }""")
        raise AssertionError(f"第 {round_number} 轮未结算或未保存成绩：{json.dumps(diagnostics, ensure_ascii=False)}") from error
    response = saved.value
    assert response.status == 201, response.text()
    result = response.json()["play"]
    expect(game.locator("#score-history-link")).to_be_visible()
    params = parse_qs(urlsplit(game.locator("#score-history-link").get_attribute("href")).query)
    assert params == {"song_id": [result["song_id"]], "difficulty": [result["chart"]["difficulty"]]}, params
    assert result["score"] > 0 and result["combo"] > 0 and 0 < result["accuracy"] <= 1, result
    assert datetime.fromisoformat(result["played_at"].replace("Z", "+00:00"))
    return result


def run_smoke() -> None:
    player = library_server = None
    with tempfile.TemporaryDirectory(prefix="maniaforge-score-history-") as temporary:
        data = Path(temporary)
        songs = data / "songs"
        shutil.copytree(LIBRARY / "fixtures", songs)
        library_file = data / "library.json"
        library_file.write_text(json.dumps({"version": 1, "roots": [str(songs)]}), encoding="utf-8")
        records_file = data / "scores.json"
        env = os.environ.copy()
        env.update({
            "MANIAFORGE_SONG_LIBRARY_FILE": str(library_file),
            "MANIAFORGE_PLAYLISTS_FILE": str(data / "playlists.json"),
            "MANIAFORGE_SETTINGS_PATH": str(data / "settings.json"),
            "MANIAFORGE_RECORDS_FILE": str(records_file),
            "MANIAFORGE_SCORE_HISTORY_FILE": str(records_file),
        })
        try:
            player_port = free_port()
            player_url = f"http://127.0.0.1:{player_port}/"
            player = start_server(ROOT / "tools/ghost_race/serve.py", player_port, env, ready="/")
            library_port = free_port()
            library_url = f"http://127.0.0.1:{library_port}/"
            library_server = start_server(LIBRARY / "serve.py", library_port, env, "--player-url", player_url, ready="/api/library")
            errors: list[str] = []
            with sync_playwright() as playwright:
                browser = playwright.chromium.launch()
                try:
                    library = browser.new_page()
                    library.on("pageerror", lambda error: errors.append(str(error)))
                    library.goto(library_url, wait_until="domcontentloaded")
                    game = launch_song(library, "Four Lanes", errors)
                    assert game.locator("#chart-audio").evaluate("audio => Math.abs(audio.duration - 24) < 0.1")
                    notes = chart_notes(LIBRARY / "fixtures/loop-study/loop-study.osu")
                    first = play_song(game, [note for index, note in enumerate(notes) if index % 4], 1)
                    print(f"真实全曲首次结算：{first['score']} 分。", flush=True)
                    second = play_song(game, notes, 2)
                    assert second["score"] > first["score"], (first["score"], second["score"])
                    expect(game.locator("#round-stats")).to_contain_text(f"{len(notes)} 个音符")
                    expect(game.locator("#round-stats")).to_contain_text("0 次漏键")
                    print(f"真实全曲再次结算：{second['score']} 分，最佳成绩已提高。", flush=True)

                    other_game = launch_song(library, "Daybreak", errors)
                    other_notes = chart_notes(LIBRARY / "fixtures/paper-satellites/paper-satellites-daybreak.osu")
                    other = play_song(other_game, other_notes, 1)
                    assert other["song_id"] != second["song_id"]
                    records = json.loads(records_file.read_text(encoding="utf-8"))
                    assert len(records) == 3, records

                    history = browser.new_page()
                    history.on("pageerror", lambda error: errors.append(str(error)))
                    history.goto(player_url.rstrip("/") + game.locator("#score-history-link").get_attribute("href"))
                    expect(history.locator("#record-count")).to_have_text("2 条记录")
                    expect(history.locator("#song-filter")).to_have_value(second["song_id"])
                    expect(history.locator("#difficulty-filter")).to_have_value("Four Lanes")
                    history.reload()
                    expect(history.locator("#record-count")).to_have_text("2 条记录")
                    expect(history.locator("#best-score")).to_have_text(f"{second['score']:,}")
                    expect(history.locator("#recent-score")).to_have_text(f"{second['score']:,}")
                    expect(history.locator("#history-body tr")).to_have_count(2)
                    expect(history.locator(".trend-point")).to_have_count(2)
                    points = history.locator(".trend-point").evaluate_all("points => points.map(p => Number(p.getAttribute('cy')))")
                    assert points[1] < points[0], points

                    history.locator("#song-filter").select_option("")
                    history.locator("#difficulty-filter").select_option("")
                    expect(history.locator("#record-count")).to_have_text("3 条记录")
                    history.locator("#difficulty-filter").select_option("Daybreak")
                    expect(history.locator("#record-count")).to_have_text("1 条记录")
                    expect(history.locator("#history-body")).to_contain_text("Paper Satellites")
                    history.locator("#song-filter").select_option(second["song_id"])
                    history.locator("#difficulty-filter").select_option("Four Lanes")
                    expect(history.locator("#record-count")).to_have_text("2 条记录")
                    play_date = second["played_at"][:10]
                    history.locator("#from-filter").fill(play_date)
                    history.locator("#to-filter").fill(play_date)
                    expect(history.locator("#record-count")).to_have_text("2 条记录")
                    next_day = (datetime.fromisoformat(play_date) + timedelta(days=1)).date().isoformat()
                    history.locator("#from-filter").fill(next_day)
                    history.locator("#to-filter").fill(next_day)
                    expect(history.locator("#record-count")).to_have_text("0 条记录")
                    history.locator("#from-filter").fill("")
                    history.locator("#to-filter").fill("")
                    history.locator("#refresh-button").click()
                    expect(history.locator("#record-count")).to_have_text("2 条记录")

                    library.reload()
                    library.get_by_role("button", name="选择 Four Lanes，4 键").click()
                    expected = f"{second['score']:,}"
                    expect(library.locator(".selected-score-summary .score-best")).to_have_text(f"最佳 {expected}")
                    expect(library.locator(".selected-score-summary .score-recent")).to_have_text(f"最近 {expected}")
                    expect(library.locator(".score-preview .score-best").filter(has_text=expected)).to_be_visible()
                    row = library.request.get(library_url + "api/library").json()["rows"]
                    summary = next(item["score_summary"] for item in row if item["difficulty"] == "Four Lanes")
                    assert summary["best"]["score"] == second["score"] == summary["recent"]["score"], summary
                    detail_link = library.locator(".selected-score-summary .score-history-link").get_attribute("href")
                    assert parse_qs(urlsplit(detail_link).query) == {"song_id": [second["song_id"]], "difficulty": ["Four Lanes"]}
                    assert not errors, errors
                    print("成绩历史冒烟通过：真实全曲、结算持久化、刷新、歌曲/难度/日期筛选、趋势图与曲库最佳/最近成绩。", flush=True)
                finally:
                    browser.close()
        finally:
            stop_server(library_server)
            stop_server(player)


if __name__ == "__main__":
    run_smoke()
