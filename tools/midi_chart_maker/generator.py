"""将标准 MIDI 旋律转换为 ManiaForge 可游玩的四键 osu!mania 谱面。"""

from __future__ import annotations

from array import array
from bisect import bisect_right
from dataclasses import dataclass
import math
from pathlib import Path
import struct
import wave


@dataclass(frozen=True)
class MidiNote:
    start_ms: int
    end_ms: int
    pitch: int
    velocity: int


@dataclass(frozen=True)
class MidiTrack:
    index: int
    name: str
    notes: tuple[MidiNote, ...]


@dataclass(frozen=True)
class MidiDocument:
    title: str
    ticks_per_beat: int
    tracks: tuple[MidiTrack, ...]
    duration_ms: int
    tempo_changes_ms: tuple[tuple[int, int], ...] = ((0, 500_000),)


class MidiFormatError(ValueError):
    """MIDI 文件不受支持或结构无效。"""


def _vlq(data: bytes, offset: int) -> tuple[int, int]:
    value = 0
    for _ in range(4):
        if offset >= len(data):
            raise MidiFormatError("MIDI 事件数据意外结束。")
        byte = data[offset]
        offset += 1
        value = (value << 7) | (byte & 0x7F)
        if not byte & 0x80:
            return value, offset
    raise MidiFormatError("MIDI 可变长度数值超过四个字节。")


def _parse_track(data: bytes) -> tuple[str, list[tuple[int, int, int]], list[tuple[int, int, int, int]], int]:
    """返回轨道名、速度变化、音符 (起始tick, 结束tick, 音高, 力度) 和轨道长度。"""
    offset = tick = running_status = 0
    name = ""
    tempos: list[tuple[int, int, int]] = []
    raw_notes: list[tuple[int, int, int, int]] = []
    pending: dict[tuple[int, int], list[tuple[int, int]]] = {}
    event_order = 0

    while offset < len(data):
        delta, offset = _vlq(data, offset)
        tick += delta
        if offset >= len(data):
            break
        status = data[offset]
        if status & 0x80:
            offset += 1
            if status < 0xF0:
                running_status = status
        elif running_status:
            status = running_status
        else:
            raise MidiFormatError("MIDI 轨道缺少事件状态字节。")

        if status == 0xFF:
            if offset >= len(data):
                raise MidiFormatError("MIDI 元事件不完整。")
            meta_type = data[offset]
            offset += 1
            length, offset = _vlq(data, offset)
            end = offset + length
            if end > len(data):
                raise MidiFormatError("MIDI 元事件数据不完整。")
            payload = data[offset:end]
            offset = end
            if meta_type == 0x03 and not name:
                name = payload.decode("utf-8", errors="replace").strip("\x00 ")
            elif meta_type == 0x51 and length == 3:
                tempo = int.from_bytes(payload, "big")
                if tempo:
                    tempos.append((tick, event_order, tempo))
                    event_order += 1
            if meta_type == 0x2F:
                break
            continue
        if status in (0xF0, 0xF7):
            length, offset = _vlq(data, offset)
            offset += length
            if offset > len(data):
                raise MidiFormatError("MIDI 系统专用事件数据不完整。")
            continue
        if status >= 0xF0:
            raise MidiFormatError("MIDI 系统实时事件无法作为轨道消息解析。")

        kind = status & 0xF0
        channel = status & 0x0F
        value_count = 1 if kind in (0xC0, 0xD0) else 2
        if offset + value_count > len(data):
            raise MidiFormatError("MIDI 通道事件数据不完整。")
        first = data[offset]
        second = data[offset + 1] if value_count == 2 else 0
        offset += value_count
        if kind == 0x90 and second > 0:
            pending.setdefault((channel, first), []).append((tick, second))
        elif kind == 0x80 or (kind == 0x90 and second == 0):
            queue = pending.get((channel, first))
            if queue:
                start_tick, velocity = queue.pop(0)
                if tick > start_tick:
                    raw_notes.append((start_tick, tick, first, velocity))

    # 某些不规范 MIDI 缺少 note-off；将其收尾到轨道的最后一个事件处。
    for (channel, pitch), queue in pending.items():
        del channel
        for start_tick, velocity in queue:
            if tick > start_tick:
                raw_notes.append((start_tick, tick, pitch, velocity))
    return name, tempos, raw_notes, tick


def read_midi(path: str | Path) -> MidiDocument:
    """读取 MIDI 轨道、音符起止和全局速度变化，不需要第三方 MIDI 库。"""
    data = Path(path).read_bytes()
    if len(data) < 14 or data[:4] != b"MThd":
        raise MidiFormatError("文件不是有效的标准 MIDI 文件。")
    header_length = int.from_bytes(data[4:8], "big")
    if header_length < 6 or 8 + header_length > len(data):
        raise MidiFormatError("MIDI 文件头不完整。")
    midi_format, track_count, division = struct.unpack(">HHH", data[8:14])
    if midi_format not in (0, 1):
        raise MidiFormatError("仅支持同步轨道格式 MIDI 0 和 MIDI 1。")
    if division & 0x8000 or division == 0:
        raise MidiFormatError("暂不支持 SMPTE 时间码 MIDI，请使用 PPQN 时间基准。")

    offset = 8 + header_length
    parsed: list[tuple[str, list[tuple[int, int, int]], list[tuple[int, int, int, int]], int]] = []
    for _ in range(track_count):
        if offset + 8 > len(data) or data[offset:offset + 4] != b"MTrk":
            raise MidiFormatError("MIDI 轨道块缺失或格式无效。")
        length = int.from_bytes(data[offset + 4:offset + 8], "big")
        offset += 8
        end = offset + length
        if end > len(data):
            raise MidiFormatError("MIDI 轨道块不完整。")
        parsed.append(_parse_track(data[offset:end]))
        offset = end

    tempo_events = sorted((event for _, events, _, _ in parsed for event in events), key=lambda event: (event[0], event[1]))
    # 同一 tick 的多个速度事件按文件顺序处理，最后一个生效。
    collapsed: list[tuple[int, int]] = [(0, 500_000)]
    for tick, _, tempo in tempo_events:
        if collapsed[-1][0] == tick:
            collapsed[-1] = (tick, tempo)
        else:
            collapsed.append((tick, tempo))
    tempo_ticks = [event[0] for event in collapsed]
    tempo_ms = [0.0]
    for index in range(1, len(collapsed)):
        previous_tick, previous_tempo = collapsed[index - 1]
        current_tick = collapsed[index][0]
        tempo_ms.append(tempo_ms[-1] + (current_tick - previous_tick) * previous_tempo / division / 1000)

    def milliseconds(tick: int) -> int:
        index = bisect_right(tempo_ticks, tick) - 1
        base_tick, tempo = collapsed[index]
        return round(tempo_ms[index] + (tick - base_tick) * tempo / division / 1000)

    # 保留绝对时间上的速度图，后续写入 osu! timing points。
    tempo_changes_ms: list[tuple[int, int]] = []
    for tick, tempo in collapsed:
        time_ms = milliseconds(tick)
        if tempo_changes_ms and tempo_changes_ms[-1][0] == time_ms:
            tempo_changes_ms[-1] = (time_ms, tempo)
        else:
            tempo_changes_ms.append((time_ms, tempo))

    tracks = []
    last_tick = 0
    for index, (name, _, raw_notes, track_end) in enumerate(parsed):
        last_tick = max(last_tick, track_end)
        notes = tuple(
            MidiNote(milliseconds(start), milliseconds(end), pitch, velocity)
            for start, end, pitch, velocity in sorted(raw_notes, key=lambda note: (note[0], note[2]))
        )
        tracks.append(MidiTrack(index, name or f"轨道 {index + 1}", notes))
    return MidiDocument(
        Path(path).stem,
        division,
        tuple(tracks),
        milliseconds(last_tick),
        tuple(tempo_changes_ms),
    )


def _thin_notes(notes: list[MidiNote], minimum_gap_ms: int) -> list[MidiNote]:
    """按密度窗口保留力度最高的音符，并确保保留音之间达到最小间隔。"""
    if minimum_gap_ms <= 0:
        return notes
    result: list[MidiNote] = []
    start = 0
    while start < len(notes):
        window_end = start + 1
        window_start_ms = notes[start].start_ms
        while (window_end < len(notes)
               and notes[window_end].start_ms - window_start_ms < minimum_gap_ms):
            window_end += 1

        # 按窗口首音切分，避免用相邻音作边界时把连续快音链式并成
        # 一个无限长片段；从胜出音开始计最小间隔，避免窗口边界挤音。
        winner = max(notes[start:window_end], key=lambda item: (item.velocity, -item.start_ms))
        result.append(winner)
        next_start_ms = winner.start_ms + minimum_gap_ms
        start = window_end
        while start < len(notes) and notes[start].start_ms < next_start_ms:
            start += 1
    return result


def generate_chart(
    document: MidiDocument,
    track_index: int,
    difficulty: str = "easy",
    hold_threshold_ms: int = 250,
    title: str | None = None,
    artist: str = "",
) -> dict:
    """生成规范化时间的四键谱面，并附带轨道试听所需音符和按键预览。"""
    if not 0 <= track_index < len(document.tracks):
        raise ValueError("所选 MIDI 轨道不存在。")
    if difficulty not in ("easy", "hard"):
        raise ValueError("难度必须是 easy 或 hard。")
    if hold_threshold_ms < 1:
        raise ValueError("长音阈值必须大于 0 毫秒。")
    source_notes = list(document.tracks[track_index].notes)
    if not source_notes:
        raise ValueError("所选轨道中没有可生成的音符。")
    # 简单档过滤更密集，标准档保留更多快速音符。
    minimum_gap_ms = 220 if difficulty == "easy" else 72
    selected = _thin_notes(source_notes, minimum_gap_ms)
    origin_ms = selected[0].start_ms
    active_tempo = document.tempo_changes_ms[0][1]
    timing_points = [{"time_ms": 0, "beat_length_ms": active_tempo / 1000}]
    for time_ms, tempo in document.tempo_changes_ms[1:]:
        if time_ms <= origin_ms:
            active_tempo = tempo
            timing_points[0]["beat_length_ms"] = active_tempo / 1000
        else:
            relative_ms = time_ms - origin_ms
            point = {"time_ms": relative_ms, "beat_length_ms": tempo / 1000}
            if timing_points[-1]["time_ms"] == relative_ms:
                timing_points[-1] = point
            else:
                timing_points.append(point)
    low_pitch = min(note.pitch for note in selected)
    high_pitch = max(note.pitch for note in selected)
    lane_busy_until = [-1, -1, -1, -1]
    lane_last_start = [-1, -1, -1, -1]
    objects: list[dict] = []
    audio_notes: list[dict] = []
    dropped = 0

    for note in selected:
        relative_start = max(0, note.start_ms - origin_ms)
        source_duration = max(0, note.end_ms - note.start_ms)
        is_hold = source_duration >= hold_threshold_ms
        relative_end = relative_start + source_duration if is_hold else relative_start
        if high_pitch == low_pitch:
            preferred_lane = 1
        else:
            preferred_lane = min(3, round((note.pitch - low_pitch) * 3 / (high_pitch - low_pitch)))
        lane = next((candidate for step in range(4)
                     if (candidate := (preferred_lane + step) % 4) >= 0
                     and lane_busy_until[candidate] <= relative_start
                     and lane_last_start[candidate] != relative_start), None)
        if lane is None:
            dropped += 1
            continue
        lane_busy_until[lane] = relative_end if is_hold else relative_start
        lane_last_start[lane] = relative_start
        objects.append({
            "time_ms": relative_start,
            "end_time_ms": relative_end,
            "column": lane,
            "is_hold": is_hold,
            "pitch": note.pitch,
            "velocity": note.velocity,
        })
        # 短音也保留一个轻柔的尾音，试听只使用已选谱面音符。
        audio_notes.append({
            "time_ms": relative_start,
            "end_time_ms": relative_start + max(source_duration, 150),
            "pitch": note.pitch,
            "velocity": note.velocity,
        })

    if not objects:
        raise ValueError("所选轨道无法生成互不冲突的四键谱面。")
    objects.sort(key=lambda item: (item["time_ms"], item["column"]))
    audio_notes.sort(key=lambda item: item["time_ms"])
    return {
        "schema_version": 1,
        "keys": 4,
        "title": title or document.title,
        "artist": artist,
        "creator": "ManiaForge MIDI 制谱器",
        "difficulty": "简单" if difficulty == "easy" else "标准",
        "track_name": document.tracks[track_index].name,
        "origin_ms": origin_ms,
        "duration_ms": max(item["end_time_ms"] for item in objects) + 1,
        "timing_points": timing_points,
        "hit_objects": objects,
        "audio_notes": audio_notes,
        "preview": {
            "lane_counts": [sum(item["column"] == lane for item in objects) for lane in range(4)],
            "note_count": len(objects),
            "dropped_conflicts": dropped,
            "difficulty": difficulty,
        },
    }


def _osu_metadata(value: object) -> str:
    """将元数据压成单行，避免 MIDI 轨道名打断谱面结构。"""
    return "".join(
        character if ord(character) >= 32 and ord(character) != 127 else " "
        for character in str(value)
    ).strip()


def to_osu(chart: dict, audio_filename: str) -> str:
    """序列化为 Ghost Race 与曲库可直接加载的 osu!mania v14 文本。"""
    safe_audio = Path(audio_filename).name
    title = _osu_metadata(chart.get("title", "MIDI 旋律"))
    artist = _osu_metadata(chart.get("artist", ""))
    creator = _osu_metadata(chart.get("creator", "ManiaForge MIDI 制谱器"))
    track_name = _osu_metadata(chart.get("track_name", ""))
    lines = [
        "osu file format v14",
        "",
        "[General]",
        f"AudioFilename: {safe_audio}",
        "AudioLeadIn: 0",
        "PreviewTime: -1",
        "Countdown: 0",
        "Mode: 3",
        "",
        "[Editor]",
        "",
        "[Metadata]",
        f"Title:{title}",
        f"TitleUnicode:{title}",
        f"Artist:{artist}",
        f"ArtistUnicode:{artist}",
        f"Creator:{creator}",
        f"Version:{chart.get('difficulty', '简单')}",
        f"Source:MIDI {track_name}",
        "Tags: MIDI 本地生成 四键练习",
        "",
        "[Difficulty]",
        "HPDrainRate:5",
        "CircleSize:4",
        "OverallDifficulty:7",
        "ApproachRate:5",
        "SliderMultiplier:1.4",
        "SliderTickRate:1",
        "",
        "[Events]",
        "//Background and video events",
        "0,0,\"\",0,0",
        "",
        "[TimingPoints]",
    ]
    for point in chart.get("timing_points", [{"time_ms": 0, "beat_length_ms": 500}]):
        lines.append(
            f"{int(point['time_ms'])},{point['beat_length_ms']:g},4,2,1,100,1,0"
        )
    lines.extend(["", "[HitObjects]"])
    for item in chart["hit_objects"]:
        x = round((item["column"] + 0.5) * 512 / 4)
        start = int(item["time_ms"])
        if item["is_hold"]:
            end = max(start + 1, int(item["end_time_ms"]))
            lines.append(f"{x},192,{start},128,0,{end}:0:0:0:0:")
        else:
            lines.append(f"{x},192,{start},1,0,0:0:0:0:")
    return "\n".join(lines) + "\n"


def render_audio(chart: dict, output_path: str | Path, sample_rate: int = 22050) -> Path:
    """用轻量正弦合成器渲染所选旋律音符的 WAV 试听音频。"""
    notes = chart.get("audio_notes", [])
    if not notes:
        raise ValueError("谱面中没有可试听的音符。")
    if sample_rate < 8000:
        raise ValueError("音频采样率过低。")
    rendered = sorted((
        round(note["time_ms"] * sample_rate / 1000),
        round(note["end_time_ms"] * sample_rate / 1000),
        int(note["pitch"]),
        int(note.get("velocity", 80)),
    ) for note in notes)
    frame_count = max(end for _, end, _, _ in rendered) + round(sample_rate * 0.25)
    output = Path(output_path)
    output.parent.mkdir(parents=True, exist_ok=True)
    chunk_size = 2048
    next_note = 0
    active: list[tuple[int, int, float, float]] = []
    with wave.open(str(output), "wb") as stream:
        stream.setnchannels(1)
        stream.setsampwidth(2)
        stream.setframerate(sample_rate)
        for chunk_start in range(0, frame_count, chunk_size):
            chunk_end = min(frame_count, chunk_start + chunk_size)
            samples = array("h")
            for frame in range(chunk_start, chunk_end):
                while next_note < len(rendered) and rendered[next_note][0] <= frame:
                    start, end, pitch, velocity = rendered[next_note]
                    frequency = 440.0 * (2 ** ((pitch - 69) / 12))
                    amplitude = min(0.28, 0.28 * velocity / 127)
                    active.append((start, end, frequency, amplitude))
                    next_note += 1
                active = [note for note in active if note[1] > frame]
                value = 0.0
                for start, end, frequency, amplitude in active:
                    elapsed = frame - start
                    remaining = end - frame
                    envelope = min(1.0, elapsed / max(1.0, sample_rate * 0.012), remaining / max(1.0, sample_rate * 0.025))
                    value += math.sin(2 * math.pi * frequency * elapsed / sample_rate) * amplitude * envelope
                samples.append(max(-32767, min(32767, round(value * 32767))))
            if samples.itemsize != 2:
                payload = b"".join(struct.pack("<h", sample) for sample in samples)
            else:
                if struct.pack("=h", 1) != struct.pack("<h", 1):
                    samples.byteswap()
                payload = samples.tobytes()
            stream.writeframesraw(payload)
    return output
