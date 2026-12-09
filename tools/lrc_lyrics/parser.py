"""Parse timestamped LRC lyrics and locate the active lyric pair."""

from __future__ import annotations

import re
from bisect import bisect_right
from typing import Any


_TAG = re.compile(r"\[(\d+):([0-5]\d)(?:[.:](\d{1,3}))?\]")
_LEADING_TAGS = re.compile(r"^(?P<tags>(?:\[\d+:[0-5]\d(?:[.:]\d{1,3})?\])+)(?P<text>.*)$")
_OFFSET = re.compile(r"\[offset:([+-]?\d+)\]", re.IGNORECASE)


def _fraction_ms(digits: str | None) -> int:
    if not digits:
        return 0
    return int(digits.ljust(3, "0"))


def parse_lrc(text: str) -> list[dict[str, Any]]:
    """Return sorted ``{"time_ms", "text", "line_id"}`` rows from common LRC tags.

    Multiple leading timestamps on one line create one cue per timestamp.
    ``line_id`` identifies the original LRC row so duplicate timestamps can
    be grouped when displaying the next distinct lyric.
    One, two, or three fractional digits mean tenths, hundredths, or
    milliseconds. A standard ``[offset:+N]`` header is included in cue times.
    Untimed metadata and blank lyric rows are ignored.
    """
    if not isinstance(text, str):
        raise TypeError("LRC 内容必须是文本")

    source_offset = 0
    for match in _OFFSET.finditer(text):
        source_offset = int(match.group(1))

    rows: list[dict[str, Any]] = []
    for line_id, raw_line in enumerate(text.lstrip("\ufeff").splitlines()):
        line = raw_line.strip()
        match = _LEADING_TAGS.match(line)
        if not match:
            continue
        lyric = match.group("text").strip()
        if not lyric:
            continue
        for minutes, seconds, fraction in _TAG.findall(match.group("tags")):
            time_ms = (int(minutes) * 60 + int(seconds)) * 1000 + _fraction_ms(fraction)
            rows.append({"time_ms": time_ms + source_offset, "text": lyric, "line_id": line_id})

    rows.sort(key=lambda row: row["time_ms"])
    return rows


def current_lyrics(
    lines: list[dict[str, Any]], audio_time_ms: float, offset_ms: int = 0
) -> dict[str, Any]:
    """Find the active and upcoming cues at real audio time.

    ``offset_ms`` shifts cue times: positive values delay display, negative
    values advance it. Before the first cue, current is ``None``; after the
    final cue, next is ``None``.
    """
    if not lines:
        return {"current": None, "next": None, "current_index": None, "next_index": None}
    cue_times = [int(row["time_ms"]) + int(offset_ms) for row in lines]
    current_index = bisect_right(cue_times, audio_time_ms) - 1
    next_index = current_index + 1
    if current_index >= 0:
        active_line_id = lines[current_index].get("line_id")
        while active_line_id is not None and next_index < len(lines) and lines[next_index].get("line_id") == active_line_id:
            next_index += 1
    current = lines[current_index] if current_index >= 0 else None
    upcoming = lines[next_index] if next_index < len(lines) else None
    return {
        "current": current,
        "next": upcoming,
        "current_index": current_index if current_index >= 0 else None,
        "next_index": next_index if next_index < len(lines) else None,
    }
