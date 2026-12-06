#!/usr/bin/env python3
"""真实浏览器验证歌单播放器的片段工具和自动推进。"""
from __future__ import annotations

import json
import os
import socket
import subprocess
import sys
import tempfile
import time
from pathlib import Path
from urllib.error import URLError
from urllib.request import Request, urlopen

os.environ["PLAYWRIGHT_BROWSERS_PATH"] = str(Path(os.environ.get("TMPDIR", "/tmp")) / "venv" / "browsers")

from playwright.sync_api import sync_playwright

ROOT = Path(__file__).resolve().parents[2]
CHART_TEXT = """osu file format v14
[General]
Mode:3
[Metadata]
Title:Setlist Smoke
Artist:ManiaForge
Version:Short
[Difficulty]
CircleSize:4
[HitObjects]
64,192,10000,1,0,0:0:0:0:
448,192,11000,1,0,0:0:0:0:
"""


def free_port() -> int:
    with socket.socket() as listener:
        listener.bind(("127.0.0.1", 0))
        return listener.getsockname()[1]


def get(base: str, path: str) -> None:
    with urlopen(base + path, timeout=2) as response:
        assert response.status == 200, f"{path} 返回 HTTP {response.status}"


def main() -> None:
    with tempfile.TemporaryDirectory(prefix="mania-setlist-player-") as temp:
        temp_dir = Path(temp)
        chart = temp_dir / "smoke.osu"
        chart.write_text(CHART_TEXT, encoding="utf-8")
        port = free_port()
        server = subprocess.Popen(
            [
                sys.executable,
                str(ROOT / "tools/setlist_builder/serve.py"),
                "--host",
                "127.0.0.1",
                "--port",
                str(port),
                "--data-dir",
                str(temp_dir / "data"),
            ],
            cwd=ROOT,
            stdout=subprocess.DEVNULL,
            stderr=subprocess.DEVNULL,
        )
        base = f"http://127.0.0.1:{port}/"
        try:
            for _ in range(100):
                if server.poll() is not None:
                    raise RuntimeError("歌单服务提前退出")
                try:
                    get(base, "player/")
                    break
                except (OSError, URLError):
                    time.sleep(0.05)
            else:
                raise RuntimeError("歌单服务未能启动")

            get(base, "section-practice/state.js")
            get(base, "section-practice/fixtures/loop-study.osu")
            get(base, "section-practice/fixtures/loop-study.wav")
            payload = {
                "name": "播放器集成冒烟",
                "charts": [
                    {"path": str(chart), "title": "第一张短谱", "rate": 1},
                    {"path": str(chart), "title": "第二张短谱", "rate": 1},
                ],
            }
            request = Request(
                base + "api/setlist",
                data=json.dumps(payload).encode("utf-8"),
                headers={"Content-Type": "application/json"},
                method="PUT",
            )
            with urlopen(request, timeout=2) as response:
                assert response.status == 200

            errors: list[str] = []
            with sync_playwright() as playwright:
                browser = playwright.chromium.launch(headless=True)
                page = browser.new_page()
                page.on("pageerror", lambda error: errors.append(str(error)))
                page.goto(base, wait_until="domcontentloaded")
                page.locator("#saved-sessions option").filter(has_text="播放器集成冒烟").wait_for(state="attached")
                page.locator("#saved-sessions").select_option(label="播放器集成冒烟")
                page.wait_for_function("document.querySelectorAll('#setlist-list .setlist-item').length === 2")
                page.locator("#play-button").click()

                player = page.frame_locator("#player-frame")
                page.wait_for_function("document.querySelector('#player-frame').src.includes('setlistIndex=1')")
                assert player.locator("#point-a").inner_text() == "A 00:00.0"
                assert player.locator("#point-b").inner_text() == "B 00:01.0"
                assert not player.locator("#loop-enabled").is_checked()
                player.locator("#loop-enabled + .switch").click()
                assert player.locator("#loop-enabled").is_checked()
                page.wait_for_function("document.querySelector('#player-frame').contentDocument.querySelector('#round-number').textContent.includes('第 1 轮')", timeout=12_000)
                player.locator("#exit-loop").click()
                page.wait_for_function("document.querySelector('#playback-title').textContent.includes('chart 2 of 2')", timeout=5_000)
                assert page.locator("#progress-label").inner_text() == "1 / 2 charts played"
                page.wait_for_function("document.querySelector('#player-frame').src.includes('setlistIndex=2')")
                page.wait_for_function("document.querySelector('#playback-title').textContent.includes('complete')", timeout=12_000)
                assert page.locator("#progress-label").inner_text() == "2 / 2 charts played"
                assert "2 charts played" in page.locator("#playback-status").inner_text()
                assert not errors, f"浏览器脚本异常：{errors}"
                browser.close()

            print("歌单播放器冒烟通过：首谱循环后退出，次谱单轮完成，两张谱面均按序推进。")
        finally:
            server.terminate()
            try:
                server.wait(timeout=5)
            except subprocess.TimeoutExpired:
                server.kill()
                server.wait(timeout=5)


if __name__ == "__main__":
    main()
