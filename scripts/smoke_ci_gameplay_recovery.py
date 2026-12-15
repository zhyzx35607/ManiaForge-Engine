#!/usr/bin/env python3
"""通过真实曲库入口完成一首歌曲，并验证成绩可从 API 读取。"""
from __future__ import annotations

import json
import os
import shlex
import shutil
import subprocess
import sys
import tempfile
from datetime import datetime
from pathlib import Path
from urllib.request import urlopen

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT))

os.environ.setdefault("PLAYWRIGHT_BROWSERS_PATH", str(Path(os.environ.get("TMPDIR", "/tmp")) / "venv" / "browsers"))

from playwright.sync_api import expect, sync_playwright
from tools.result_replay.smoke import free_port, start_server, stop_server


LIBRARY = ROOT / "tools/song_library"
PLAYER_SERVER = ROOT / "tools/ghost_race/serve.py"
LIBRARY_SERVER = LIBRARY / "serve.py"
CHART_FILE = LIBRARY / "fixtures/loop-study/loop-study.osu"
KEYS = "sdkl"


def chart_notes(path: Path) -> list[tuple[int, int, int]]:
    notes = []
    section = ""
    for raw_line in path.read_text(encoding="utf-8").splitlines():
        line = raw_line.strip()
        if line.startswith("["):
            section = line
        elif section == "[HitObjects]" and line:
            parts = line.split(",")
            at_ms = int(parts[2])
            lane = min(3, int(parts[0]) * 4 // 512)
            end_ms = int(parts[5].split(":", 1)[0]) if int(parts[3]) & 128 else at_ms + 1
            notes.append((at_ms, lane, end_ms))
    assert notes, "真实谱面没有可游玩的音符"
    return notes


def arm_inputs(page, notes: list[tuple[int, int, int]]) -> None:
    actions = []
    for at_ms, lane, end_ms in notes:
        actions.append({"at_ms": max(0, at_ms - 70), "key": KEYS[lane], "action": "keydown"})
        actions.append({"at_ms": max(0, end_ms - 70), "key": KEYS[lane], "action": "keyup"})
    actions.sort(key=lambda action: action["at_ms"])
    page.evaluate("""actions => {
        const audio = document.querySelector('#chart-audio');
        let next = 0;
        const tick = () => {
            if (!audio.paused && !audio.muted && !audio.seeking) {
                const now = audio.currentTime * 1000;
                while (next < actions.length && actions[next].at_ms <= now) {
                    const item = actions[next++];
                    document.dispatchEvent(new KeyboardEvent(item.action, {
                        key: item.key,
                        code: `Key${item.key.toUpperCase()}`,
                        bubbles: true,
                        cancelable: true,
                    }));
                }
            }
            if (next < actions.length && !audio.ended) requestAnimationFrame(tick);
        };
        requestAnimationFrame(tick);
    }""", actions)


def launch_command(script: Path, port: int, *args: str) -> str:
    return shlex.join([sys.executable, str(script), "--port", str(port), *args])


def run_smoke() -> None:
    player = library = None
    with tempfile.TemporaryDirectory(prefix="maniaforge-ci-gameplay-recovery-") as temporary:
        data = Path(temporary)
        song_root = data / "loop-study"
        shutil.copytree(LIBRARY / "fixtures/loop-study", song_root)
        library_file = data / "song-library.json"
        library_file.write_text(
            json.dumps({"version": 1, "roots": [str(song_root)]}, ensure_ascii=False) + "\n",
            encoding="utf-8",
        )
        records_file = data / "records.json"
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
            print(f"启动播放器服务：{launch_command(PLAYER_SERVER, player_port)}", flush=True)
            player = start_server(PLAYER_SERVER, player_port, env, ready="/")

            library_port = free_port()
            library_url = f"http://127.0.0.1:{library_port}/"
            library_args = ("--player-url", player_url)
            print(f"启动曲库服务：{launch_command(LIBRARY_SERVER, library_port, *library_args)}", flush=True)
            library = start_server(LIBRARY_SERVER, library_port, env, *library_args, ready="/api/library")

            page_errors: list[str] = []
            with sync_playwright() as playwright:
                browser = playwright.chromium.launch()
                library_page = browser.new_page()
                library_page.set_default_timeout(10_000)
                library_page.on("pageerror", lambda error: page_errors.append(str(error)))
                library_page.goto(library_url, wait_until="domcontentloaded")
                expect(library_page.get_by_role("button", name="选择 Four Lanes，4 键")).to_be_visible()
                library_page.get_by_role("button", name="选择 Four Lanes，4 键").click()
                with library_page.expect_popup() as popup:
                    library_page.locator("#launch-button").click()

                game = popup.value
                game.set_default_timeout(10_000)
                game.on("pageerror", lambda error: page_errors.append(str(error)))
                game.wait_for_load_state("domcontentloaded")
                game.wait_for_function("document.querySelector('#chart-audio').readyState >= 4")
                expect(game.locator("#chart-title")).to_contain_text("Loop Study")
                expect(game.locator("#chart-details")).to_contain_text("Four Lanes")
                assert game.locator("#chart-audio").evaluate("audio => Math.abs(audio.duration - 24) < 0.1")

                game.locator("#ghost-select").select_option("target")
                if game.locator("#loop-enabled").is_checked():
                    game.locator("label.toggle").filter(has=game.locator("#loop-enabled")).click()
                assert not game.locator("#loop-enabled").is_checked(), "应关闭循环以完成一次全曲游玩"
                game.locator("#clear-clip").click()

                notes = chart_notes(CHART_FILE)
                arm_inputs(game, notes)
                with game.expect_response(
                    lambda response: response.url.endswith("/api/results") and response.request.method == "POST",
                    timeout=40_000,
                ) as saved:
                    game.locator("#start-button").click()
                    game.wait_for_function(
                        "document.querySelector('#race-state').textContent === '第 1 轮完成'",
                        timeout=40_000,
                    )
                response = saved.value
                assert response.status == 201, response.text()
                result = response.json()["play"]
                expect(game.locator("#round-stats")).to_contain_text(f"{len(notes)} 个音符")
                expect(game.locator("#round-stats")).to_contain_text("0 次漏键")
                assert result["chart"]["title"] == "Loop Study", result
                assert result["chart"]["difficulty"] == "Four Lanes", result
                assert result["score"] > 0 and result["combo"] > 0, result
                assert 0 < result["accuracy"] <= 1, result
                datetime.fromisoformat(result["played_at"].replace("Z", "+00:00"))

                with urlopen(f"{player_url}api/records", timeout=5) as records_response:
                    assert records_response.status == 200
                    records_payload = json.loads(records_response.read().decode("utf-8"))
                assert len(records_payload["records"]) == 1, records_payload
                stored_result = records_payload["records"][0]
                assert stored_result["song_id"] == result["song_id"], stored_result
                assert stored_result["score"] == result["score"], stored_result
                assert stored_result["chart"]["difficulty"] == "Four Lanes", stored_result

                file_records = json.loads(records_file.read_text(encoding="utf-8"))
                assert len(file_records) == 1, file_records
                assert file_records[0]["song_id"] == result["song_id"], file_records[0]

                cli_command = [
                    sys.executable,
                    "-m",
                    "tools.score_history.cli",
                    "list",
                    "--song",
                    "Loop Study",
                    "--difficulty",
                    "Four Lanes",
                    "--json",
                ]
                print(f"运行成绩历史命令：{shlex.join(cli_command)}", flush=True)
                cli_result = subprocess.run(
                    cli_command,
                    cwd=ROOT,
                    env=env,
                    check=True,
                    capture_output=True,
                    text=True,
                )
                cli_payload = json.loads(cli_result.stdout)
                assert len(cli_payload["records"]) == 1, cli_payload
                assert cli_payload["records"][0]["song_id"] == result["song_id"], cli_payload
                assert cli_payload["best"]["score"] == result["score"], cli_payload
                assert not page_errors, f"浏览器运行异常：{page_errors}"
                browser.close()

            print(
                f"真实游玩冒烟通过：从曲库加载 Loop Study / Four Lanes，完成 {len(notes)} 个音符并读取到 {result['score']} 分成绩。",
                flush=True,
            )
        finally:
            stop_server(library)
            stop_server(player)


if __name__ == "__main__":
    run_smoke()
