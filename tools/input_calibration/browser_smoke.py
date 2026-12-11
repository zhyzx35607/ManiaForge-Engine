#!/usr/bin/env python3
"""Run the input calibration flow in Chromium with real browser keyboard input."""

from __future__ import annotations

import os
import queue
import re
import subprocess
import sys
import tempfile
import threading
import time
from pathlib import Path

try:
    from playwright.sync_api import sync_playwright
except ImportError as error:  # pragma: no cover - exercised only without optional dependency
    raise SystemExit("需要 Python Playwright：python3 -m pip install playwright") from error


ROOT = Path(__file__).resolve().parents[2]
CHART = "/section-practice/fixtures/loop-study.osu"
MAX_ROUND_ATTEMPTS = 4


def start_server(settings_path: Path) -> tuple[subprocess.Popen[str], str]:
    environment = {**os.environ, "MANIAFORGE_SETTINGS_PATH": str(settings_path)}
    process = subprocess.Popen(
        [sys.executable, "-u", str(ROOT / "tools/ghost_race/serve.py"), "--host", "127.0.0.1", "--port", "0"],
        cwd=ROOT,
        env=environment,
        stdout=subprocess.PIPE,
        stderr=subprocess.STDOUT,
        text=True,
        bufsize=1,
    )
    lines: queue.Queue[str] = queue.Queue()

    def collect_output() -> None:
        assert process.stdout is not None
        for line in process.stdout:
            lines.put(line)

    threading.Thread(target=collect_output, daemon=True).start()
    deadline = time.monotonic() + 10
    output = ""
    while time.monotonic() < deadline:
        if process.poll() is not None:
            raise RuntimeError(f"播放器服务提前退出：{output}")
        try:
            output += lines.get(timeout=max(0.01, deadline - time.monotonic()))
        except queue.Empty:
            break
        match = re.search(r"http://127\.0\.0\.1:(\d+)/", output)
        if match:
            return process, f"http://127.0.0.1:{match.group(1)}/"
    process.terminate()
    raise RuntimeError(f"等待播放器服务超时：{output}")


def tap_to_audio_targets(page, offset_ms: float) -> None:
    targets = page.evaluate("session.targets.slice()")
    assert len(targets) == 24, f"预期 24 个测量拍，实际 {len(targets)} 拍"
    performance_now = page.evaluate("performance.now()")
    monotonic_now = time.monotonic()
    for target in targets:
        deadline = monotonic_now + (target - performance_now + offset_ms) / 1000
        remaining = deadline - time.monotonic()
        if remaining > 0:
            time.sleep(remaining)
        # Playwright sends an actual keyboard input through Chromium's input pipeline.
        page.keyboard.press("Space")


def suggestion_value(page) -> float:
    label = page.locator("#suggestion").inner_text().strip()
    normalized = label.replace("−", "-").replace("+", "")
    match = re.search(r"-?\d+(?:\.\d+)?", normalized)
    assert match, f"未显示校准建议：{label}"
    return float(match.group())


def run_round(page, expected_sign: int) -> float:
    for attempt in range(1, MAX_ROUND_ATTEMPTS + 1):
        page.get_by_role("button", name="试听并开始敲击").click()
        page.wait_for_function(
            "() => typeof session !== 'undefined' && session && session.targets.length === 24 "
            "&& context && context.state === 'running' && scheduledClicks.length === 32",
            timeout=8_000,
        )
        tap_to_audio_targets(page, 35 if expected_sign > 0 else -25)
        try:
            page.wait_for_function("() => session && session.done", timeout=25_000)
        except Exception as error:
            state = page.evaluate("""() => ({
              done: session?.done,
              audioState: context?.state,
              audioTime: context?.currentTime,
              elapsed: context && session ? context.currentTime - session.startAt : null,
              phase: document.querySelector('#phase').textContent,
              count: document.querySelector('#tapCount').textContent,
              eventCount: document.querySelectorAll('#events .event').length,
              targets: session?.targets.length,
            })""")
            raise AssertionError(f"本轮校准未正常结束：{state}") from error
        count = page.locator("#tapCount").inner_text()
        if count.startswith("24 "):
            break
        if attempt == MAX_ROUND_ATTEMPTS:
            raise AssertionError(
                f"{MAX_ROUND_ATTEMPTS} 次真实键盘校准均未记录完整 24 拍，最后一轮为：{count}"
            )
        print(f"本轮实际记录 {count}；清空后重测（{attempt}/{MAX_ROUND_ATTEMPTS - 1}）", flush=True)
        page.get_by_role("button", name="重新校准").click()
        page.wait_for_function("document.querySelector('#tapCount').textContent.startsWith('0 ')")

    assert page.locator("#events .event").count() == 24, "逐拍时差分布未展示完整"
    value = suggestion_value(page)
    if expected_sign > 0:
        assert 0 < value < 120, f"正向敲击偏差建议异常：{value} ms"
        assert int(page.locator("#late").inner_text()) > 0, "正向偏差未计入延后分布"
    else:
        assert -120 < value < 0, f"反向敲击偏差建议异常：{value} ms"
        assert int(page.locator("#early").inner_text()) > 0, "反向偏差未计入提前分布"
    return value


def main() -> None:
    server = None
    try:
        with tempfile.TemporaryDirectory(prefix="maniaforge-input-calibration-") as temporary:
            settings_path = Path(temporary) / "settings.json"
            server, base_url = start_server(settings_path)
            with sync_playwright() as playwright:
                browser = playwright.chromium.launch(headless=True)
                try:
                    page = browser.new_page()
                    page.set_default_timeout(8_000)
                    errors: list[str] = []
                    page.on("pageerror", lambda error: errors.append(str(error)))

                    page.goto(base_url, wait_until="networkidle")
                    assert page.get_by_role("region", name="游戏设置").get_by_role(
                        "link", name="输入偏移校准"
                    ).count() == 1, "校准入口不在播放器的游戏设置区"
                    page.get_by_role("region", name="游戏设置").get_by_role(
                        "link", name="输入偏移校准"
                    ).click()
                    page.wait_for_function("document.querySelector('#savedOffset').textContent === '+0.0 ms'")

                    first = run_round(page, 1)
                    page.get_by_role("button", name="重新校准").click()
                    assert page.locator("#tapCount").inner_text().startswith("0 "), "重测没有清空上一轮采样"
                    second = run_round(page, -1)

                    page.get_by_role("button", name="应用建议").click()
                    recommended = float(page.locator("#draft").input_value())
                    adjusted = round(recommended + 7.5, 1)
                    page.locator("#draft").fill(str(adjusted))
                    page.get_by_role("button", name="保存偏移").click()
                    page.wait_for_function(
                        "value => document.querySelector('#savedOffset').textContent === value",
                        arg=f"{adjusted:+.1f} ms",
                    )
                    stored = page.evaluate("fetch('/api/settings').then(response => response.json())")
                    assert stored["timing_offset_ms"] == adjusted, "保存值没有写入玩家设置"

                    page.get_by_role("link", name="返回播放器").click()
                    page.wait_for_function(
                        "value => document.querySelector('#timing-offset-label').textContent.includes(value)",
                        arg=f"{adjusted:+.1f} ms",
                    )
                    page.locator("#chart-select").select_option(CHART)
                    page.wait_for_function("!document.querySelector('#start-button').disabled")
                    page.get_by_role("button", name="开始练习").click()
                    page.wait_for_function(
                        "document.querySelector('#race-state').textContent.includes('练习中')",
                        timeout=10_000,
                    )
                    assert f"{adjusted:+.1f} ms" in page.locator("#timing-offset-label").inner_text()
                    assert not errors, f"浏览器运行时报错：{errors}"

                    print(
                        "Chromium 实跑通过：从游戏设置进入；两轮各记录 24 次键盘输入 "
                        f"（建议 {first:+.1f} ms、{second:+.1f} ms）；应用建议并微调至 "
                        f"{adjusted:+.1f} ms 后保存；播放器读回该值并进入原创 CC0 短谱。"
                    )
                finally:
                    browser.close()
    finally:
        if server is not None and server.poll() is None:
            server.terminate()
            try:
                server.wait(timeout=3)
            except subprocess.TimeoutExpired:
                server.kill()
                server.wait()


if __name__ == "__main__":
    main()
