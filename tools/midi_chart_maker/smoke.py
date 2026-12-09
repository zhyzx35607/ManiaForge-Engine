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

from tools.midi_chart_maker.generator import read_midi  # noqa: E402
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


def _verify_audio(path: Path) -> None:
    with wave.open(str(path), "rb") as audio:
        assert audio.getnchannels() == 1
        assert audio.getsampwidth() == 2
        assert audio.getframerate() >= 8000
        assert audio.getnframes() > audio.getframerate() * 4
        samples = audio.readframes(audio.getnframes())
    assert any(sample[0] for sample in struct.iter_unpack("<h", samples)), f"{path.name} 是静音文件"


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


def main() -> None:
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
            assert len(objects) == generated["note_count"]
            assert [sum(item["column"] == lane for item in objects) for lane in range(4)] == generated["lane_counts"]
            _verify_audio(audio_path)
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
