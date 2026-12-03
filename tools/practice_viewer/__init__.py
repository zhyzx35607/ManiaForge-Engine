"""Local osu!mania chart preview and practice player."""

from __future__ import annotations

from pathlib import Path


def parse_chart_text(chart_text: str) -> dict:
    """Read the timing and lane data needed to preview a mania chart."""
    sections: dict[str, list[str]] = {}
    active_section = ""
    for source_line in chart_text.splitlines():
        line = source_line.strip()
        if not line or line.startswith("//"):
            continue
        if line.startswith("[") and line.endswith("]"):
            active_section = line[1:-1]
            sections.setdefault(active_section, [])
        elif active_section:
            sections[active_section].append(line)

    general = _section_values(sections.get("General", []))
    metadata = _section_values(sections.get("Metadata", []))
    difficulty = _section_values(sections.get("Difficulty", []))
    if int(general.get("Mode", "0")) != 3:
        raise ValueError("The selected chart is not osu!mania (Mode: 3).")

    key_count = int(difficulty.get("CircleSize", "0"))
    if key_count not in (4, 7):
        raise ValueError(f"Only 4-key and 7-key mania charts are supported, found {key_count}.")

    hit_objects = sections.get("HitObjects", [])
    if not hit_objects:
        raise ValueError("The chart does not contain any hit objects.")

    notes = []
    duration_ms = 0
    for line_number, line in enumerate(hit_objects, start=1):
        fields = line.split(",")
        try:
            x = int(fields[0])
            start_ms = int(fields[2])
            object_type = int(fields[3])
        except (IndexError, ValueError) as error:
            raise ValueError(f"Invalid hit object on chart line {line_number}.") from error

        column = min(key_count - 1, max(0, x * key_count // 512))
        end_ms = start_ms
        if object_type & 128:
            try:
                end_ms = int(fields[5].split(":", 1)[0])
            except (IndexError, ValueError) as error:
                raise ValueError(f"Invalid hold note on chart line {line_number}.") from error
            if end_ms < start_ms:
                raise ValueError(f"Hold note ends before it starts on chart line {line_number}.")

        notes.append({"column": column, "start_ms": start_ms, "end_ms": end_ms})
        duration_ms = max(duration_ms, end_ms)

    notes.sort(key=lambda note: note["start_ms"])
    title = metadata.get("TitleUnicode") or metadata.get("Title") or "Mania Practice"
    artist = metadata.get("ArtistUnicode") or metadata.get("Artist")
    if artist:
        title = f"{title} · {artist}"
    return {
        "title": title,
        "key_count": key_count,
        "audio_offset_ms": 0,
        "duration_ms": duration_ms + 1500,
        "notes": notes,
    }


def parse_chart(chart_path: str | Path) -> dict:
    """Read a chart from disk and return its preview data."""
    return parse_chart_text(Path(chart_path).read_text(encoding="utf-8-sig"))


def chart_ms_to_media_seconds(chart_ms: int | float, audio_offset_ms: int | float) -> float:
    """Convert chart time to audio media time for a positive chart offset."""
    return (chart_ms + audio_offset_ms) / 1000


def media_seconds_to_chart_ms(media_seconds: int | float, audio_offset_ms: int | float) -> int:
    """Convert audio media time to chart time for a positive chart offset."""
    return round(media_seconds * 1000 - audio_offset_ms)


def _section_values(lines: list[str]) -> dict[str, str]:
    values = {}
    for line in lines:
        if ":" in line:
            key, value = line.split(":", 1)
            values[key.strip()] = value.strip()
    return values


__all__ = [
    "chart_ms_to_media_seconds",
    "media_seconds_to_chart_ms",
    "parse_chart",
    "parse_chart_text",
]
