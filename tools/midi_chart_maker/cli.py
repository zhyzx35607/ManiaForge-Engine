#!/usr/bin/env python3
"""用本地 MIDI 生成可游玩的 ManiaForge 四键谱面。"""

from __future__ import annotations

import argparse
import json
import re
import sys
from pathlib import Path
from typing import Any

if __package__ in (None, ""):
    sys.path.insert(0, str(Path(__file__).resolve().parents[2]))

from tools.midi_chart_maker.generator import generate_chart, read_midi, render_audio, to_osu  # noqa: E402


class ChineseArgumentParser(argparse.ArgumentParser):
    def format_usage(self) -> str:
        return super().format_usage().replace("usage: ", "用法：", 1)

    def format_help(self) -> str:
        return super().format_help().replace("usage: ", "用法：", 1)


def _clean_text(value: str) -> str:
    return re.sub(r"[\r\n\x00-\x1f]", " ", value).strip()


def _file_stem(value: str) -> str:
    stem = re.sub(r'[<>:"/\\|?*\x00-\x1f]', "_", _clean_text(value)).strip(" .")
    return stem or "MIDI旋律"


def generate_to_directory(
    midi_path: str | Path,
    track_number: int,
    difficulty: str,
    hold_threshold_ms: int,
    output_dir: str | Path,
    title: str = "",
    artist: str = "",
) -> dict[str, Any]:
    """生成一档谱面及其配套 WAV；对外轨道编号从 1 开始。"""
    if track_number < 1:
        raise ValueError("旋律轨道编号从 1 开始。")
    document = read_midi(midi_path)
    if track_number > len(document.tracks):
        raise ValueError(f"轨道编号无效；此 MIDI 共 {len(document.tracks)} 条轨道。")

    selected_title = _clean_text(title) or document.title
    selected_artist = _clean_text(artist)
    chart = generate_chart(
        document,
        track_number - 1,
        difficulty=difficulty,
        hold_threshold_ms=hold_threshold_ms,
        title=selected_title,
        artist=selected_artist,
    )
    label = chart["difficulty"]
    stem = _file_stem(chart["title"])
    destination = Path(output_dir).expanduser().resolve()
    destination.mkdir(parents=True, exist_ok=True)
    audio_path = destination / f"{stem} [{label}].wav"
    chart_path = destination / f"{stem} [{label}].osu"

    render_audio(chart, audio_path)
    chart_path.write_text(to_osu(chart, audio_path.name), encoding="utf-8")
    preview = chart["preview"]
    return {
        "track_number": track_number,
        "track_name": document.tracks[track_number - 1].name,
        "difficulty": difficulty,
        "difficulty_label": label,
        "chart_path": str(chart_path),
        "audio_path": str(audio_path),
        "note_count": preview["note_count"],
        "lane_counts": preview["lane_counts"],
        "hold_count": sum(note["is_hold"] for note in chart["hit_objects"]),
        "dropped_conflicts": preview["dropped_conflicts"],
        # 供本地页面复用同一份已序列化谱面数据绘制生成结果预览。
        "notes": chart["hit_objects"],
    }


def _inspect(path: Path, as_json: bool) -> int:
    document = read_midi(path)
    if as_json:
        print(json.dumps({
            "title": document.title,
            "duration_ms": document.duration_ms,
            "ticks_per_quarter": document.ticks_per_beat,
            "tempos": [
                {"time_ms": time_ms, "bpm": 60_000_000 / microseconds_per_beat}
                for time_ms, microseconds_per_beat in document.tempo_changes_ms
            ],
            "tracks": [
                {
                    "index": track.index + 1,
                    "number": track.index + 1,
                    "name": track.name,
                    "note_count": len(track.notes),
                    "notes": [
                        {
                            "pitch": note.pitch,
                            "velocity": note.velocity,
                            "start_ms": note.start_ms,
                            "end_ms": note.end_ms,
                        }
                        for note in track.notes
                    ],
                }
                for track in document.tracks
            ],
        }, ensure_ascii=False, indent=2))
        return 0
    print(f"MIDI：{path}")
    print(f"曲名：{document.title} · 时长约 {document.duration_ms / 1000:.1f} 秒")
    for track in document.tracks:
        print(f"  {track.index + 1}. {track.name} · {len(track.notes)} 个音符")
    if not document.tracks:
        print("此文件没有可选择的轨道。")
    return 0


def main(argv: list[str] | None = None) -> int:
    parser = ChineseArgumentParser(
        description="读取本地 MIDI 轨道，生成四键 osu!mania 谱面和试听 WAV。",
        usage="%(prog)s {inspect,generate} ...",
        add_help=False,
    )
    parser._positionals.title = "子命令"
    parser._optionals.title = "选项"
    parser.add_argument("-h", "--help", action="help", help="显示此帮助信息并退出")
    commands = parser.add_subparsers(dest="command", required=True)

    inspect = commands.add_parser("inspect", help="查看 MIDI 曲名、轨道和音符数量", add_help=False)
    inspect._positionals.title = "位置参数"
    inspect._optionals.title = "选项"
    inspect.add_argument("-h", "--help", action="help", help="显示此帮助信息并退出")
    inspect.add_argument("midi", type=Path, metavar="MIDI文件", help="要查看的本地 MIDI 文件")
    inspect.add_argument("--json", action="store_true", help="以 JSON 输出轨道列表")

    generate = commands.add_parser("generate", help="从选定轨道生成一档谱面及 WAV", add_help=False)
    generate._positionals.title = "位置参数"
    generate._optionals.title = "选项"
    generate.add_argument("-h", "--help", action="help", help="显示此帮助信息并退出")
    generate.add_argument("midi", type=Path, metavar="MIDI文件", help="要转换的本地 MIDI 文件")
    generate.add_argument("--track", type=int, required=True, metavar="编号", help="旋律轨道编号，从 1 开始；先用 inspect 查看")
    generate.add_argument("--difficulty", choices=("easy", "hard"), default="easy", metavar="难度", help="音符密度：easy（简单）或 hard（标准），默认 easy")
    generate.add_argument("--hold-threshold-ms", type=int, default=250, metavar="毫秒", help="达到该时长的音符生成成长按，默认 250")
    generate.add_argument("--output-dir", type=Path, required=True, metavar="目录", help="谱面与 WAV 的输出目录")
    generate.add_argument("--title", default="", metavar="曲名", help="覆盖 MIDI 中的曲名")
    generate.add_argument("--artist", default="", metavar="艺术家", help="谱面显示的艺术家名称")
    generate.add_argument("--json", action="store_true", help="以 JSON 输出生成结果")

    args = parser.parse_args(argv)
    try:
        if args.command == "inspect":
            if not args.midi.is_file():
                raise ValueError(f"找不到 MIDI 文件：{args.midi}")
            return _inspect(args.midi, args.json)
        result = generate_to_directory(
            args.midi,
            args.track,
            args.difficulty,
            args.hold_threshold_ms,
            args.output_dir,
            title=args.title,
            artist=args.artist,
        )
    except (OSError, ValueError) as error:
        print(f"制谱失败：{error}", file=sys.stderr)
        return 2

    if args.json:
        print(json.dumps(result, ensure_ascii=False, indent=2))
    else:
        print(f"已生成 {result['difficulty_label']} 谱面：{result['chart_path']}")
        print(f"试听音频：{result['audio_path']}")
        print(f"轨道：{result['track_name']} · 音符：{result['note_count']} 个（长按 {result['hold_count']} 个）")
        print("四键分布：" + " / ".join(str(count) for count in result["lane_counts"]))
        if result["dropped_conflicts"]:
            print(f"提示：有 {result['dropped_conflicts']} 个重叠音符无法分配到四键，已略过。")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
