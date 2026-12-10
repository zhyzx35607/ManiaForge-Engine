#!/usr/bin/env python3
"""Exercise the song library UI in Chromium with isolated fixture data."""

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

from playwright.sync_api import expect, sync_playwright


TOOL_DIR = Path(__file__).resolve().parent
REPO_ROOT = TOOL_DIR.parents[1]
SERVER = TOOL_DIR / "serve.py"
PLAYER_SERVER = REPO_ROOT / "tools" / "ghost_race" / "serve.py"
FIXTURES = TOOL_DIR / "fixtures"


def free_port() -> int:
    with socket.socket() as listener:
        listener.bind(("127.0.0.1", 0))
        return listener.getsockname()[1]


def start_server(
    script: Path,
    port: int,
    environment: dict[str, str],
    *arguments: str,
    readiness_path: str,
) -> subprocess.Popen:
    process = subprocess.Popen(
        [sys.executable, str(script), "--port", str(port), *arguments],
        cwd=REPO_ROOT,
        env=environment,
        stdout=subprocess.DEVNULL,
        stderr=subprocess.DEVNULL,
    )
    deadline = time.monotonic() + 10
    while time.monotonic() < deadline:
        if process.poll() is not None:
            raise RuntimeError(f"server {script.name} exited with status {process.returncode}")
        try:
            with urllib.request.urlopen(f"http://127.0.0.1:{port}{readiness_path}", timeout=1):
                return process
        except OSError:
            time.sleep(0.1)
    process.terminate()
    process.wait(timeout=5)
    raise RuntimeError(f"server {script.name} did not become ready")


def stop_server(process: subprocess.Popen) -> None:
    if process.poll() is None:
        process.terminate()
        try:
            process.wait(timeout=5)
        except subprocess.TimeoutExpired:
            process.kill()
            process.wait(timeout=5)


def assert_playlist_order(page, expected: tuple[str, str]) -> None:
    rows = page.locator("#playlist-items li")
    expect(rows).to_have_count(len(expected))
    for index, label in enumerate(expected):
        expect(rows.nth(index)).to_contain_text(label)


def run_smoke() -> None:
    with tempfile.TemporaryDirectory(prefix="maniaforge-song-library-smoke-") as temporary:
        root = Path(temporary)
        loop_root = root / "loop-study"
        paper_root = root / "paper-satellites"
        shutil.copytree(FIXTURES / "loop-study", loop_root)
        shutil.copytree(FIXTURES / "paper-satellites", paper_root)
        library_file = root / "song-library.json"
        library_file.write_text(
            json.dumps({"version": 1, "roots": [str(loop_root), str(paper_root)]}, indent=2) + "\n",
            encoding="utf-8",
        )
        environment = os.environ.copy()
        environment["MANIAFORGE_SONG_LIBRARY_FILE"] = str(library_file)
        environment["MANIAFORGE_PLAYLISTS_FILE"] = str(root / "playlists.json")
        environment["MANIAFORGE_SETTINGS_PATH"] = str(root / "settings.json")
        player_port = free_port()
        player_url = f"http://127.0.0.1:{player_port}/"
        player = start_server(PLAYER_SERVER, player_port, environment, readiness_path="/")
        process = None
        try:
            port = free_port()
            process = start_server(
                SERVER,
                port,
                environment,
                "--player-url",
                player_url,
                readiness_path="/api/library",
            )
            with sync_playwright() as playwright:
                browser = playwright.chromium.launch()
                try:
                    page = browser.new_page()
                    page.goto(f"http://127.0.0.1:{port}/", wait_until="networkidle")
                    cards = page.locator("#song-list .song-card")
                    expect(cards).to_have_count(2)
                    expect(cards.locator("h3", has_text="Paper Satellites")).to_be_visible()
                    expect(page.get_by_role("heading", name="Loop Study")).to_be_visible()

                    count = page.locator("#result-count")
                    page.locator("#search-input").fill("Paper Satellites")
                    expect(cards).to_have_count(1)
                    expect(count).to_have_text("1 首歌曲 · 2 张谱面")
                    expect(page.get_by_role("heading", name="Paper Satellites")).to_be_visible()
                    page.locator("#search-input").fill("")

                    page.locator("#search-input").fill("ManiaForge")
                    page.locator("#difficulty-min").fill("2")
                    page.locator("#difficulty-max").fill("4")
                    page.locator("#key-filter").select_option("4")
                    expect(cards).to_have_count(1)
                    expect(count).to_have_text("1 首歌曲 · 1 张谱面")
                    paper_card = cards.filter(has=page.get_by_role("heading", name="Paper Satellites"))
                    expect(paper_card.locator(".difficulty-select")).to_have_count(1)
                    expect(paper_card.get_by_role("button", name="选择 Daybreak，4 键")).to_be_visible()

                    page.locator("#clear-filters").click()
                    expect(page.locator("#search-input")).to_have_value("")
                    expect(page.locator("#difficulty-min")).to_have_value("")
                    expect(page.locator("#difficulty-max")).to_have_value("")
                    expect(page.locator("#key-filter")).to_have_value("all")
                    expect(cards).to_have_count(2)
                    expect(count).to_have_text("2 首歌曲 · 3 张谱面")

                    page.locator("#search-input").fill("ManiaForge")
                    page.locator("#difficulty-min").fill("2")
                    page.locator("#difficulty-max").fill("4")
                    page.locator("#key-filter").select_option("4")
                    page.get_by_role("button", name="选择 Daybreak，4 键").click()
                    expect(page.locator("#selected-title")).to_have_text("Paper Satellites")
                    expect(page.locator("#selected-difficulty")).to_have_text("Daybreak")
                    expect(page.locator("#launch-button")).to_be_enabled()
                    with page.expect_popup() as player_popup:
                        page.locator("#launch-button").click()
                    game = player_popup.value
                    game.wait_for_load_state("networkidle")
                    expect(game.locator("#chart-title")).to_contain_text("Paper Satellites")
                    expect(game.locator("#chart-details")).to_contain_text("Daybreak")
                    expect(game.locator("#start-button")).to_be_enabled()
                    game.locator("#start-button").click()
                    expect(game.locator("#start-button")).to_be_disabled()
                    expect(game.locator("#pause-button")).to_be_enabled()

                    page.locator("#clear-filters").click()
                    page.get_by_role("button", name="收藏 Paper Satellites").click()
                    page.locator("#favorite-filter").select_option("favorites")
                    expect(cards).to_have_count(1)
                    expect(cards.locator("h3", has_text="Paper Satellites")).to_be_visible()
                    page.locator("#favorite-filter").select_option("all")
                    expect(cards).to_have_count(2)

                    page.locator("#playlist-name").fill("Timing review")
                    page.locator("#playlist-create-form button[type=submit]").click()
                    expect(page.locator("#playlist-select option")).to_have_count(1)
                    page.get_by_role("button", name="选择 Four Lanes，4 键").click()
                    page.locator("#playlist-add-button").click()
                    page.get_by_role("button", name="选择 Daybreak，4 键").click()
                    page.locator("#playlist-add-button").click()
                    expect(page.locator("#playlist-items li")).to_have_count(2)
                    page.locator("#playlist-items li").nth(1).get_by_role("button", name="将第 2 项上移").click()
                    assert_playlist_order(page, ("Paper Satellites", "Loop Study"))

                    audio = paper_root / "paper-satellites.wav"
                    backup = paper_root / "paper-satellites.wav.smoke-backup"
                    audio.rename(backup)
                    try:
                        page.get_by_role("button", name="重新扫描目录").click()
                        missing = page.locator("#playlist-missing")
                        expect(missing).to_be_visible()
                        expect(missing).to_contain_text("缺少音频文件")
                        expect(page.locator("#playlist-start-button")).to_be_disabled()
                        missing.get_by_role("button", name="从歌单移除").click()
                        expect(missing).to_be_hidden()
                        expect(page.locator("#playlist-items li")).to_have_count(1)
                    finally:
                        backup.rename(audio)

                    page.get_by_role("button", name="重新扫描目录").click()
                    page.get_by_role("button", name="选择 Daybreak，4 键").click()
                    page.locator("#playlist-add-button").click()
                    page.locator("#playlist-items li").nth(1).get_by_role("button", name="将第 2 项上移").click()
                    assert_playlist_order(page, ("Paper Satellites", "Loop Study"))

                    stop_server(process)
                    process = start_server(
                        SERVER,
                        port,
                        environment,
                        "--player-url",
                        player_url,
                        readiness_path="/api/library",
                    )
                    page.reload(wait_until="networkidle")
                    expect(cards).to_have_count(2)
                    expect(page.locator("#playlist-select option")).to_have_text("Timing review")
                    assert_playlist_order(page, ("Paper Satellites", "Loop Study"))
                    page.locator("#favorite-filter").select_option("favorites")
                    expect(cards).to_have_count(1)
                    expect(page.get_by_role("heading", name="Paper Satellites")).to_be_visible()
                finally:
                    browser.close()
        finally:
            if process is not None:
                stop_server(process)
            stop_server(player)


if __name__ == "__main__":
    run_smoke()
    print("Song library browser smoke passed.")
