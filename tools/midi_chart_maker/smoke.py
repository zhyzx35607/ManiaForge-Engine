#!/usr/bin/env python3
"""从原创 MIDI 生成两档可游玩谱面与试听音频，并验证曲库导入。"""

from __future__ import annotations

import json
import struct
import subprocess
import sys
import tempfile
import wave
from pathlib import Path


REPO_ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(REPO_ROOT))

from tools.midi_chart_maker.generator import MidiNote, _thin_notes, read_midi  # noqa: E402
from tools.song_library.index import scan_root  # noqa: E402


DEMO_MIDI = Path(__file__).resolve().parent / "examples" / "original-melody.mid"
EXPECTED_NOTE_TIMES = [
    (0, 500),
    (500, 750),
    (750, 1500),
    (1500, 2000),
    (2000, 2400),
    (2400, 2600),
    (2600, 3200),
    (3200, 3600),
    (3600, 4400),
]


def _verify_audio(path: Path, note_times_ms: list[int]) -> None:
    with wave.open(str(path), "rb") as audio:
        assert audio.getnchannels() == 1
        assert audio.getsampwidth() == 2
        sample_rate = audio.getframerate()
        assert sample_rate >= 8000
        assert audio.getnframes() > sample_rate * 4
        samples = audio.readframes(audio.getnframes())
    decoded = [sample[0] for sample in struct.iter_unpack("<h", samples)]
    assert any(decoded), f"{path.name} 是静音文件"
    for note_time_ms in note_times_ms:
        # 读谱面事件本身，而不是 MIDI 输入，核对合成 WAV 在对应位置确有声音。
        start = round(note_time_ms * sample_rate / 1000)
        window = decoded[start + sample_rate // 200 : start + sample_rate * 35 // 1000]
        assert window and max(map(abs, window)) > 100, (
            f"{path.name} 在谱面 {note_time_ms}ms 音符附近没有试听声音"
        )


def _read_osu_objects(path: Path) -> list[dict[str, int | bool]]:
    text = path.read_text(encoding="utf-8")
    assert "Mode: 3" in text and "CircleSize:4" in text
    assert f"AudioFilename: {path.with_suffix('.wav').name}" in text
    section = False
    objects: list[dict[str, int | bool]] = []
    for line in text.splitlines():
        if line == "[HitObjects]":
            section = True
            continue
        if section and line.startswith("["):
            break
        if not section or not line.strip() or line.startswith("//"):
            continue
        x, _y, time, kind, _sound, *tail = line.split(",")
        is_hold = int(kind) == 128
        end_time = int(tail[0].split(":", 1)[0]) if is_hold else int(time)
        objects.append({
            "time_ms": int(time),
            "end_time_ms": end_time,
            "column": min(3, int(float(x) // 128)),
            "is_hold": is_hold,
        })
    assert objects, f"{path.name} 没有可解析的音符"
    return objects


def _read_osu_timing_points(path: Path) -> list[tuple[int, float, int]]:
    text = path.read_text(encoding="utf-8")
    section = False
    points = []
    for line in text.splitlines():
        if line == "[TimingPoints]":
            section = True
            continue
        if section and line.startswith("["):
            break
        if section and line.strip() and not line.startswith("//"):
            fields = line.split(",")
            if len(fields) >= 8 and fields[6] == "1":
                points.append((int(fields[0]), float(fields[1]), int(fields[2])))
    return points


def main() -> None:
    boundary_notes = [
        MidiNote(0, 40, 60, 20),
        MidiNote(219, 259, 62, 127),
        MidiNote(220, 260, 64, 80),
        MidiNote(440, 480, 65, 80),
    ]
    thinned = _thin_notes(boundary_notes, 220)
    assert [note.start_ms for note in thinned] == [219, 440], (
        "简单档密度筛选应按力度取样，并保证相邻保留音至少间隔阈值"
    )

    document = read_midi(DEMO_MIDI)
    melody_tracks = [track for track in document.tracks if track.notes]
    assert len(melody_tracks) == 1, "原创示例应包含一条旋律轨"
    melody = melody_tracks[0]
    actual_note_times = [(note.start_ms, note.end_ms) for note in melody.notes]
    assert actual_note_times == EXPECTED_NOTE_TIMES, (
        f"速度变化前后音符时间不符：{actual_note_times}"
    )

    with tempfile.TemporaryDirectory(prefix="mania-midi-smoke-") as temporary:
        output_dir = Path(temporary)
        charts: dict[str, list[dict[str, int | bool]]] = {}
        chart_paths: set[Path] = set()
        for difficulty, label in (("easy", "简单"), ("hard", "标准")):
            result = subprocess.run(
                [
                    sys.executable,
                    "-m",
                    "tools.midi_chart_maker.cli",
                    "generate",
                    str(DEMO_MIDI),
                    "--track",
                    str(melody.index + 1),
                    "--difficulty",
                    difficulty,
                    "--hold-threshold-ms",
                    "300",
                    "--output-dir",
                    str(output_dir),
                    "--title",
                    "原创旋律示例",
                    "--artist",
                    "ManiaForge",
                    "--json",
                ],
                check=True,
                capture_output=True,
                text=True,
                encoding="utf-8",
                cwd=REPO_ROOT,
            )
            generated = json.loads(result.stdout)
            chart_path = Path(generated["chart_path"])
            audio_path = Path(generated["audio_path"])
            assert generated["difficulty"] == difficulty
            assert len(generated["lane_counts"]) == 4
            assert all(count > 0 for count in generated["lane_counts"])
            objects = _read_osu_objects(chart_path)
            assert _read_osu_timing_points(chart_path) == [(0, 500.0, 4), (2000, 400.0, 4)], (
                "osu! timing points 应保留 120 BPM 到 150 BPM 的速度变化和 4/4 拍号"
            )
            assert len(objects) == generated["note_count"]
            assert [sum(item["column"] == lane for item in objects) for lane in range(4)] == generated["lane_counts"]
            _verify_audio(audio_path, [int(item["time_ms"]) for item in objects])
            assert any(item["is_hold"] for item in objects), "谱面应包含长音"
            charts[difficulty] = objects
            chart_paths.add(chart_path.resolve())

        easy = charts["easy"]
        hard = charts["hard"]
        easy_times = {item["time_ms"] for item in easy}
        hard_times = {item["time_ms"] for item in hard}
        assert len(easy) < len(hard), "简单档应比标准档音符更少"
        assert {1500, 2000, 2400}.issubset(easy_times), "简单档应保留变速点前后的节奏"
        assert {2600, 3200, 3600}.issubset(hard_times), "标准档变速后的节奏时间不正确"
        post_change_hold = next(item for item in hard if item["time_ms"] == 2600)
        assert post_change_hold["is_hold"] and post_change_hold["end_time_ms"] == 3200

        rows = scan_root(output_dir)
        assert {Path(row["chart_path"]).resolve() for row in rows} == chart_paths
        assert all(row["keys"] == 4 and row["audio_exists"] for row in rows), (
            "曲库必须识别四键谱面并找到配套音频"
        )

    print("通过：速度变化前后时间、两档密度、长音、四键分布、试听音频和曲库导入均正常。")


if __name__ == "__main__":
    main()
