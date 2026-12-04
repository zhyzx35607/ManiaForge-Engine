"""Small osu!mania reader for the local practice viewer."""

from __future__ import annotations

import math
from pathlib import Path


def read_chart(path: Path) -> dict:
    try:
        text = path.read_text(encoding="utf-8-sig")
    except (OSError, UnicodeError) as error:
        raise ValueError(f"Cannot read chart: {error}") from error

    section = ""
    mode = None
    key_count = None
    metadata = {"title": "", "artist": "", "creator": "", "version": ""}
    objects = []
    for line_number, raw in enumerate(text.splitlines(), 1):
        line = raw.strip()
        if not line or line.startswith("//"):
            continue
        if line.startswith("[") and line.endswith("]"):
            section = line[1:-1].lower()
            continue
        if section in ("general", "difficulty", "metadata") and ":" in line:
            key, value = (part.strip() for part in line.split(":", 1))
            if section == "general" and key.lower() == "mode":
                try:
                    mode = int(value)
                except ValueError as error:
                    raise ValueError(f"Invalid Mode on line {line_number}.") from error
            elif section == "difficulty" and key.lower() == "circlesize":
                try:
                    parsed = float(value)
                except ValueError as error:
                    raise ValueError(f"Invalid CircleSize on line {line_number}.") from error
                if math.isfinite(parsed) and parsed.is_integer():
                    key_count = int(parsed)
            elif section == "metadata" and key.lower() in metadata:
                metadata[key.lower()] = value
            continue
        if section != "hitobjects":
            continue

        fields = line.split(",")
        if len(fields) < 5:
            raise ValueError(f"Malformed hit object on line {line_number}.")
        try:
            x = float(fields[0])
            time = float(fields[2])
            object_type = int(fields[3])
        except ValueError as error:
            raise ValueError(f"Invalid hit object on line {line_number}.") from error
        if not math.isfinite(x) or not math.isfinite(time) or not 0 <= x <= 512:
            raise ValueError(f"Invalid hit object position or time on line {line_number}.")
        if object_type & 128:
            if len(fields) < 6 or not fields[5].split(":", 1)[0]:
                raise ValueError(f"Hold note has no end time on line {line_number}.")
            try:
                end_time = float(fields[5].split(":", 1)[0])
            except ValueError as error:
                raise ValueError(f"Invalid hold end time on line {line_number}.") from error
            if not math.isfinite(end_time) or end_time < time:
                raise ValueError(f"Invalid hold end time on line {line_number}.")
            is_hold = True
        elif object_type & 1:
            end_time = time
            is_hold = False
        else:
            raise ValueError(f"Unsupported hit object type on line {line_number}.")
        objects.append({
            "time_ms": round(time),
            "end_time_ms": round(end_time),
            "column": 0,
            "is_hold": is_hold,
            "_x": x,
        })

    if mode != 3:
        raise ValueError("Chart must be osu!mania (Mode: 3).")
    if key_count not in (4, 7):
        raise ValueError("Chart must have 4 or 7 keys (CircleSize: 4 or 7).")
    if not objects:
        raise ValueError("Chart has no readable Mania notes.")

    for obj in objects:
        obj["column"] = min(key_count - 1, int(obj.pop("_x") * key_count / 512))
    objects.sort(key=lambda obj: (obj["time_ms"], obj["column"]))
    return {
        "keys": key_count,
        "title": metadata["title"] or "Untitled Mania chart",
        "artist": metadata["artist"],
        "creator": metadata["creator"],
        "difficulty": metadata["version"] or "Mania",
        "origin_ms": objects[0]["time_ms"],
        "duration_ms": max(obj["end_time_ms"] for obj in objects),
        "objects": objects,
    }
