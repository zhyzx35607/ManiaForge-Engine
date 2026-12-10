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
FIXTURES = TOOL_DIR / "fixtures"


def free_port() -> int:
    with socket.socket() as listener:
        listener.bind(("127.0.0.1", 0))
        return listener.getsockname()[1]


def start_server(port: int, environment: dict[str, str]) -> subprocess.Popen:
    process = subprocess.Popen(
        [sys.executable, str(SERVER), "--port", str(port)],
        cwd=REPO_ROOT,
        env=environment,
        stdout=subprocess.DEVNULL,
        stderr=subprocess.DEVNULL,
    )
    deadline = time.monotonic() + 10
    while time.monotonic() < deadline:
        if process.poll() is not None:
            raise RuntimeError(f"song library server exited with status {process.returncode}")
        try:
            with urllib.request.urlopen(f"http://127.0.0.1:{port}/api/library", timeout=1):
                return process
        except OSError:
            time.sleep(0.1)
    process.terminate()
    process.wait(timeout=5)
    raise RuntimeError("song library server did not become ready")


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
        port = free_port()
        process = start_server(port, environment)

        try:
            with sync_playwright() as playwright:
                browser = playwright.chromium.launch()
                try:
                    page = browser.new_page()
                    page.goto(f"http://127.0.0.1:{port}/", wait_until="networkidle")
                    cards = page.locator("#song-list .song-card")
                    expect(cards).to_have_count(2)
                    expect(page.get_by_role("heading", name="Paper Satellites")).to_be_visible()
                    expect(page.get_by_role("heading", name="Loop Study")).to_be_visible()

                    page.get_by_role("button", name="收藏 Paper Satellites").click()
                    page.locator("#favorite-filter").select_option("favorites")
                    expect(cards).to_have_count(1)
                    expect(page.get_by_role("heading", name="Paper Satellites")).to_be_visible()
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
                    process = start_server(port, environment)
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
            stop_server(process)


if __name__ == "__main__":
    run_smoke()
    print("Song library browser smoke passed.")
