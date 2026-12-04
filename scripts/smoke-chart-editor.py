#!/usr/bin/env python3
"""Exercise the local chart editor, its export, and both chart loaders."""

from __future__ import annotations

import json
import os
import re
import subprocess
import sys
import tempfile
import wave
from pathlib import Path
from urllib.request import urlopen


ROOT = Path(__file__).resolve().parents[1]
CHART = ROOT / "tools/chart_editor/fixtures/clockwork-bloom.osu"
AUDIO = ROOT / "tools/chart_editor/fixtures/clockwork-bloom.wav"


def start_server(script: Path, child_environment: dict[str, str]) -> tuple[subprocess.Popen[str], str]:
    process = subprocess.Popen(
        [sys.executable, "-u", str(script), "--host", "127.0.0.1", "--port", "0"],
        cwd=ROOT,
        env=child_environment,
        stdout=subprocess.PIPE,
        stderr=subprocess.STDOUT,
        text=True,
    )
    assert process.stdout is not None
    ready = process.stdout.readline().strip()
    match = re.search(r"ready at (http://\S+)", ready)
    if not match:
        process.terminate()
        output = process.communicate(timeout=5)[0]
        raise RuntimeError(f"Could not start {script}: {ready}\n{output}")
    return process, match.group(1)


def stop_server(process: subprocess.Popen[str]) -> None:
    if process.poll() is None:
        process.terminate()
        try:
            process.wait(timeout=5)
        except subprocess.TimeoutExpired:
            process.kill()
            process.wait(timeout=5)
    if process.stdout:
        process.stdout.close()


def section_text(source: str, name: str) -> str:
    lines = source.splitlines(keepends=True)
    start = next(index for index, line in enumerate(lines) if line.strip() == f"[{name}]")
    end = next(
        (index for index in range(start + 1, len(lines)) if lines[index].lstrip().startswith("[")),
        len(lines),
    )
    return "".join(lines[start:end])


def edit_chart(source: str) -> str:
    node_script = r"""
const assert = require('node:assert/strict');
const editorApi = require(`${process.env.MANIA_EDITOR_ROOT}/tools/chart_editor/app.js`);
const model = require(`${process.env.MANIA_EDITOR_ROOT}/tools/chart_editor/model.js`);
const player = require(`${process.env.MANIA_EDITOR_ROOT}/tools/ghost_race/app.js`);
const editor = editorApi.createController(model);
const chart = editor.loadChart(require('node:fs').readFileSync(0, 'utf8'));
const initialCount = chart.notes.length;

const temporary = editor.addTap(2, 5250);
assert.equal(chart.notes.length, initialCount + 1);
assert.equal(editor.undo(), true);
assert.equal(chart.notes.length, initialCount);

const movedTap = chart.notes.find(note => note.startMs === 500);
const snappedStart = model.snapTime(612, chart, 4);
assert.equal(snappedStart, 625);
editor.moveNote(movedTap.id, 3, snappedStart);
const hold = chart.notes.find(note => note.endMs !== null);
editor.setHoldEnd(hold.id, model.snapTime(2625, chart, 4));
editor.addTap(1, model.snapTime(2380, chart, 4));
const removedTap = chart.notes.find(note => note.startMs === 3500);
assert.equal(editor.deleteNote(removedTap.id), true);

const exported = editor.exportText();
const reparsed = model.parse(exported);
assert.equal(reparsed.notes.length, initialCount);
assert.deepEqual(reparsed.metadata, chart.metadata);
assert.deepEqual(reparsed.timingPoints, chart.timingPoints);
assert.ok(reparsed.notes.some(note => note.lane === 3 && note.startMs === 625));
assert.ok(reparsed.notes.some(note => note.lane === 1 && note.startMs === 2375));
assert.ok(reparsed.notes.some(note => note.endMs === 2625));
assert.ok(!reparsed.notes.some(note => note.startMs === 3500));
assert.match(exported, /448,192,625,1,0,0:0:0:0:/);
assert.equal(player.decodeChart(`#osu=${player.encodeChart(exported)}`), exported);
const playerChart = player.parseOsu(exported);
assert.equal(playerChart.keys, 4);
assert.equal(playerChart.objects.length, initialCount);
assert.equal(playerChart.objects.find(note => note.is_hold).raw_end_time_ms, 2625);
process.stdout.write(exported);
"""
    child_environment = os.environ.copy()
    child_environment["MANIA_EDITOR_ROOT"] = str(ROOT)
    result = subprocess.run(
        ["node", "-e", node_script],
        cwd=ROOT,
        env=child_environment,
        input=source,
        text=True,
        capture_output=True,
        check=True,
    )
    return result.stdout


def main() -> None:
    original = CHART.read_text(encoding="utf-8")
    with wave.open(str(AUDIO), "rb") as audio:
        assert audio.getnframes() / audio.getframerate() >= 6

    with tempfile.TemporaryDirectory(prefix="chart-editor-smoke-", dir=ROOT) as scratch:
        records_file = Path(scratch) / "records.json"
        child_environment = os.environ.copy()
        child_environment["MANIAFORGE_RECORDS_FILE"] = str(records_file)
        processes: list[subprocess.Popen[str]] = []
        try:
            editor_server, editor_base = start_server(ROOT / "tools/chart_editor/serve.py", child_environment)
            processes.append(editor_server)
            player_server, player_base = start_server(ROOT / "tools/ghost_race/serve.py", child_environment)
            processes.append(player_server)

            editor_page = urlopen(editor_base, timeout=5).read().decode("utf-8")
            assert "ManiaForge Chart Editor" in editor_page
            assert editor_page.index("model.js") < editor_page.index("app.js")
            audio_bytes = urlopen(f"{editor_base}/fixtures/{AUDIO.name}", timeout=5).read()
            assert audio_bytes[:4] == b"RIFF" and audio_bytes[8:12] == b"WAVE"

            player_page = urlopen(player_base, timeout=5).read().decode("utf-8")
            editor_route = urlopen(f"{player_base}/editor/", timeout=5).read().decode("utf-8")
            assert "Ghost Race" in player_page and "Edit this chart" in player_page
            assert "ManiaForge Chart Editor" in editor_route
            for asset in ("model.js", "app.js", "styles.css"):
                assert urlopen(f"{player_base}/editor/{asset}", timeout=5).status == 200

            exported = edit_chart(original)
            assert section_text(exported, "TimingPoints") == section_text(original, "TimingPoints")
            assert CHART.read_text(encoding="utf-8") == original
            edited_path = Path(scratch) / "clockwork-bloom-edited.osu"
            edited_path.write_text(exported, encoding="utf-8")

            parsed = subprocess.run(
                ["cargo", "run", "-q", "-p", "mania-parser", "--", "parse", str(edited_path)],
                cwd=ROOT,
                text=True,
                capture_output=True,
                check=True,
            )
            parser_report = json.loads(parsed.stdout)
            assert parser_report["diagnostics"] == []
            assert len(parser_report["chart"]["hit_objects"]) == 6

            engine = subprocess.run(
                ["cargo", "run", "-q", "-p", "mania-cli", "--", "inspect", str(edited_path), "--json"],
                cwd=ROOT,
                text=True,
                capture_output=True,
                check=True,
            )
            engine_chart = json.loads(engine.stdout)
            assert engine_chart["metadata"]["title"] == "Clockwork Bloom"
            assert len(engine_chart["hit_objects"]) == 6
            assert len(engine_chart["timing_points"]) == 3
            print("chart editor checks: local launch, edits/undo, export, player handoff, and Rust chart loading")
        finally:
            for process in reversed(processes):
                stop_server(process)


if __name__ == "__main__":
    main()
