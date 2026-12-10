#!/usr/bin/env python3
"""用真实浏览器验证编辑器试听，以及保存键位在练习判定中的生效情况。"""
from __future__ import annotations

import os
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
START_MS = 11_500
END_MS = 12_600
NOTE_MS = 12_000
HOLD_END_MS = 12_500
INPUT_LEAD_MS = 70


def free_port() -> int:
    with socket.socket() as listener:
        listener.bind(("127.0.0.1", 0))
        return listener.getsockname()[1]


def set_range(page, value: int) -> None:
    page.locator("#timeline-position").evaluate(
        "(input, value) => { input.value = String(value); input.dispatchEvent(new Event('input', {bubbles:true})); input.dispatchEvent(new Event('change', {bubbles:true})); }",
        value,
    )


def wait_for_round_start(page, number: int) -> None:
    try:
        page.wait_for_function(
            "number => document.querySelector('#race-state').textContent === `第 ${number} 轮练习中`",
            arg=number,
            timeout=10_000,
        )
    except Exception as error:
        state = page.locator("#race-state").inner_text()
        notice = page.locator("#notice").inner_text()
        raise AssertionError(f"未进入第 {number} 轮练习：状态={state!r}，提示={notice!r}") from error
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
        media = page.locator("#chart-audio").evaluate(
            "audio => ({currentTime: audio.currentTime, duration: audio.duration, paused: audio.paused, "
            "muted: audio.muted, seeking: audio.seeking, readyState: audio.readyState, currentSrc: audio.currentSrc})"
        )
        raise AssertionError(f"进入练习后音频未到谱面起点：媒体={media!r}") from error


def wait_for_audio_time(page, target_ms: int) -> None:
    page.wait_for_function(
        "target => { const audio = document.querySelector('#chart-audio'); "
        "return !audio.paused && !audio.muted && !audio.seeking && audio.currentTime * 1000 >= target; }",
        arg=target_ms - INPUT_LEAD_MS,
        polling=5,
        timeout=10_000,
    )


def wait_for_round_result(page, number: int) -> str:
    page.wait_for_function(
        "number => document.querySelector('#round-number').textContent === `第 ${number} 轮`",
        arg=number,
        timeout=10_000,
    )
    stats = page.locator("#round-stats").inner_text()
    assert "1 个音符" in stats, f"选段判定范围错误：{stats}"
    return stats


def stop_server(server: subprocess.Popen[bytes] | None) -> None:
    if server is None or server.poll() is not None:
        return
    server.terminate()
    try:
        server.wait(timeout=5)
    except subprocess.TimeoutExpired:
        server.kill()
        server.wait(timeout=5)


def main() -> None:
    port = free_port()
    server: subprocess.Popen[bytes] | None = None
    browser = None
    with tempfile.TemporaryDirectory(prefix="maniaforge-keybinding-") as temporary:
        server_env = os.environ.copy()
        server_env["MANIAFORGE_SETTINGS_PATH"] = str(Path(temporary) / "settings.json")
        server_env["MANIAFORGE_RECORDS_FILE"] = str(Path(temporary) / "records.json")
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
                    with urlopen(base, timeout=1):
                        break
                except (OSError, URLError):
                    time.sleep(0.05)
            else:
                raise RuntimeError("练习播放器服务未能启动")

            page_errors: list[str] = []
            with sync_playwright() as playwright:
                browser = playwright.chromium.launch(headless=True)
                context = browser.new_context()
                player = context.new_page()
                player.set_default_timeout(10_000)
                player.on("pageerror", lambda error: page_errors.append(str(error)))
                player.goto(base, wait_until="domcontentloaded")
                player.wait_for_function("document.querySelector('#chart-title').textContent.includes('Loop Study')")
                assert player.locator('a[href="/keybinding-editor/"]').count() == 1, "设置入口未连接按键布局编辑器"
                player.locator("#ghost-select").select_option("target")
                player.wait_for_function("!document.querySelector('#start-button').disabled")
                player.wait_for_function("document.querySelector('#chart-audio').readyState >= 4", timeout=8_000)
                assert player.locator("#chart-audio").evaluate("audio => audio.currentSrc.includes('loop-study.wav')")
                set_range(player, START_MS)
                player.locator("#mark-a").click()
                set_range(player, END_MS)
                player.locator("#mark-b").click()
                if player.locator("#loop-enabled").is_checked():
                    player.locator("label.toggle").filter(has=player.locator("#loop-enabled")).click()
                assert not player.locator("#loop-enabled").is_checked()

                editor = context.new_page()
                editor.set_default_timeout(10_000)
                editor.on("pageerror", lambda error: page_errors.append(str(error)))
                editor.goto(base + player.locator('a[href="/keybinding-editor/"]').get_attribute("href"), wait_until="domcontentloaded")
                editor.wait_for_function("document.querySelector('#save-state').dataset.state === 'saved'")
                editor.locator('#lane-list button[data-capture="0"]').click()
                editor.keyboard.press("g")
                assert editor.locator('#lane-list [data-lane="0"] kbd').inner_text() == "G"
                editor.locator('#lane-list button[data-capture="1"]').click()
                editor.keyboard.press("g")
                assert not editor.locator("#conflicts").is_hidden(), "重复按键没有显示冲突提示"
                assert editor.locator("#save-layout").is_disabled(), "存在按键冲突时仍允许保存"
                editor.locator('#lane-list button[data-capture="1"]').click()
                editor.keyboard.press("d")
                assert editor.locator("#conflicts").is_hidden()
                editor.locator("#save-layout").click()
                editor.wait_for_function("document.querySelector('#save-state').textContent === '布局已保存，并用于后续游玩'")
                assert editor.evaluate("async () => (await (await fetch('/api/settings')).json()).keybindings[0]") == "G"

                editor.locator("#start-trial").click()
                editor.keyboard.down("g")
                editor.wait_for_function(
                    "document.querySelector('#trial-status').textContent.includes('试听中') "
                    "&& document.querySelector('.trial-lane[data-trial-lane=\"0\"]').classList.contains('is-active')",
                    timeout=1_000,
                )
                editor.keyboard.up("g")

                player.bring_to_front()
                assert "S · D · K · L" in player.locator("#key-hint").inner_text(), "旧布局初始状态未就绪，无法验证开始时刷新设置"
                player.locator("#start-button").click()
                wait_for_round_start(player, 1)
                assert player.locator("#key-hint").inner_text().startswith("G · D · K · L"), "开始练习时没有应用已保存的 G 键布局"
                wait_for_audio_time(player, NOTE_MS)
                player.keyboard.down("s")
                player.keyboard.up("s")
                missed = wait_for_round_result(player, 1)
                assert "1 次漏键" in missed, f"旧键 S 应漏过轨道 1 的音符：{missed}"

                player.locator("#restart-button").click()
                wait_for_round_start(player, 2)
                wait_for_audio_time(player, NOTE_MS)
                player.keyboard.down("g")
                wait_for_audio_time(player, HOLD_END_MS)
                player.keyboard.up("g")
                hit = wait_for_round_result(player, 2)
                assert "0 次漏键" in hit and "最高 1 连击" in hit, f"新键 G 未命中轨道 1：{hit}"
                assert not page_errors, f"浏览器脚本异常：{page_errors}"
                browser.close()
                browser = None

            print("按键布局真实浏览器冒烟通过：编辑并保存 G、显示冲突、试听响应，旧键 S 漏击且新键 G 命中。")
        finally:
            stop_server(server)


if __name__ == "__main__":
    main()
