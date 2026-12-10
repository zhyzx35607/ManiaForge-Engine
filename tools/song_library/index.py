"""Read chart metadata from supported local Mania chart formats."""

from __future__ import annotations

import hashlib
import json
import math
import re
import unicodedata
from pathlib import Path
from typing import Any


MAX_CHART_BYTES = 16 * 1024 * 1024
SUPPORTED_SUFFIXES = {".osu", ".sm", ".json"}


def _song_id(title: str, artist: str) -> str:
    identity = "\0".join(
        unicodedata.normalize("NFKC", value).strip().casefold()
        for value in (artist, title)
    )
    return hashlib.sha256(identity.encode("utf-8")).hexdigest()[:16]


def _preview_time_ms(value: str | None, *, seconds: bool = False) -> int | None:
    if value is None:
        return None
    try:
        time = float(value)
    except ValueError:
        return None
    if not math.isfinite(time) or time < 0:
        return None
    return round(time * (1000 if seconds else 1))


def _row(
    path: Path,
    *,
    title: str,
    artist: str = "",
    mapper: str = "",
    difficulty: str,
    keys: int | None,
    audio: str | None = None,
    preview_time_ms: int | None = None,
    format: str,
    overall_difficulty: float | None = None,
    warnings: list[str] | None = None,
    chart_index: int | None = None,
) -> dict[str, Any]:
    chart_path = str(path.resolve())
    title = title or path.parent.name or path.stem
    audio_path = None
    if audio:
        candidate = Path(audio)
        audio_path = str((candidate if candidate.is_absolute() else path.parent / candidate).resolve())
    audio_exists = bool(audio_path and Path(audio_path).is_file())
    notices = list(warnings or [])
    if not audio_path:
        notices.append("No audio filename is listed in this chart.")
    elif not audio_exists:
        notices.append(f"Missing audio: {audio_path}")
    row = {
        "song_id": _song_id(title, artist),
        "title": title,
        "artist": artist,
        "mapper": mapper,
        "difficulty": difficulty or path.stem,
        "overall_difficulty": overall_difficulty,
        "keys": keys,
        "chart_path": chart_path,
        "audio_path": audio_path,
        "audio_exists": audio_exists,
        "preview_time_ms": preview_time_ms,
        "format": format,
        "warnings": notices,
    }
    if chart_index is not None:
        row["chart_index"] = chart_index
    return row


def _unreadable(path: Path, format: str, reason: str) -> dict[str, Any]:
    title = path.parent.name or path.stem
    return _row(
        path,
        title=title,
        difficulty=path.stem,
        keys=None,
        format=format,
        warnings=[f"Unreadable chart: {reason}"],
    )


def _read(path: Path) -> str:
    with path.open("rb") as source:
        data = source.read(MAX_CHART_BYTES + 1)
    if len(data) > MAX_CHART_BYTES:
        raise ValueError(f"chart exceeds {MAX_CHART_BYTES} bytes")
    return data.decode("utf-8-sig")


def _osu(path: Path, text: str) -> dict[str, Any]:
    values: dict[str, dict[str, str]] = {}
    section = ""
    object_lines: list[str] = []
    malformed_objects = 0
    for raw_line in text.splitlines():
        line = raw_line.strip()
        if not line or line.startswith("//"):
            continue
        if line.startswith("[") and line.endswith("]"):
            section = line[1:-1]
            values.setdefault(section, {})
            continue
        if section == "HitObjects":
            fields = line.split(",")
            try:
                x, _y, time, kind = float(fields[0]), float(fields[1]), int(fields[2]), int(fields[3])
                if not 0 <= x < 512 or time < 0 or kind & ~(1 | 2 | 4 | 8 | 128) or kind & (2 | 8) or not kind & (1 | 128):
                    raise ValueError
                if kind & 128:
                    end_time = int(fields[5].split(":", 1)[0])
                    if end_time < time:
                        raise ValueError
                object_lines.append(line)
            except (IndexError, ValueError):
                malformed_objects += 1
        elif ":" in line:
            key, value = line.split(":", 1)
            values.setdefault(section, {})[key.strip()] = value.strip()

    general = values.get("General", {})
    metadata = values.get("Metadata", {})
    difficulty_data = values.get("Difficulty", {})
    warnings: list[str] = []
    if not text.lstrip().startswith("osu file format v"):
        warnings.append("Unreadable chart: missing osu file format header.")
    if general.get("Mode") != "3":
        warnings.append("Unreadable chart: expected osu!mania Mode: 3.")
    try:
        # CircleSize is an integer in osu!mania and the engine parser rejects
        # fractional values. Do not silently turn malformed values like 4.5
        # into a valid four-key chart.
        keys = int(difficulty_data["CircleSize"])
        if not 1 <= keys <= 18:
            raise ValueError
    except (KeyError, ValueError):
        keys = None
        warnings.append("Unreadable chart: CircleSize must be between 1 and 18.")
    try:
        overall_difficulty = float(difficulty_data["OverallDifficulty"])
        if not math.isfinite(overall_difficulty) or not 0 <= overall_difficulty <= 10:
            raise ValueError
    except (KeyError, ValueError):
        overall_difficulty = None
    if "HitObjects" not in values:
        warnings.append("Unreadable chart: missing HitObjects section.")
    elif not object_lines:
        warnings.append("Chart has no readable hit objects.")
    if malformed_objects:
        warnings.append(f"Unreadable chart: {malformed_objects} malformed hit object(s).")
    title = metadata.get("TitleUnicode") or metadata.get("Title") or path.parent.name or path.stem
    artist = metadata.get("ArtistUnicode") or metadata.get("Artist", "")
    return _row(
        path,
        title=title,
        artist=artist,
        mapper=metadata.get("Creator", ""),
        difficulty=metadata.get("Version", path.stem),
        keys=keys,
        overall_difficulty=overall_difficulty,
        audio=general.get("AudioFilename"),
        preview_time_ms=_preview_time_ms(general.get("PreviewTime")),
        format="osu",
        warnings=warnings,
    )


def _sm(path: Path, text: str) -> list[dict[str, Any]]:
    tags = {
        key.upper(): value.strip()
        for key, value in re.findall(r"#(TITLE|ARTIST|MUSIC|SAMPLESTART)\s*:\s*([^;]*);", text, re.IGNORECASE)
    }
    title = tags.get("TITLE", path.parent.name or path.stem)
    artist = tags.get("ARTIST", "")
    audio = tags.get("MUSIC")
    preview_time_ms = _preview_time_ms(tags.get("SAMPLESTART"), seconds=True)
    rows = []
    for index, match in enumerate(re.finditer(r"#NOTES\s*:\s*(.*?);", text, re.IGNORECASE | re.DOTALL), 1):
        fields = [part.strip() for part in match.group(1).split(":", 5)]
        if len(fields) != 6 or fields[0].casefold() != "dance-single":
            continue
        description, difficulty = fields[1], fields[2]
        chart_rows = [line.strip() for line in re.split(r"[\n,]", fields[5]) if line.strip()]
        if not chart_rows or any(not re.fullmatch(r"[0-3]{4}", row) for row in chart_rows):
            warnings = ["Unreadable chart: malformed StepMania dance-single note data."]
        else:
            warnings = []
        rows.append(
            _row(
                path,
                title=title,
                artist=artist,
                mapper=description,
                difficulty=difficulty or f"Chart {index}",
                keys=4,
                audio=audio,
                preview_time_ms=preview_time_ms,
                format="sm",
                warnings=warnings,
                chart_index=index,
            )
        )
    if not rows:
        rows.append(_unreadable(path, "sm", "no supported dance-single #NOTES chart found."))
    return rows


def _json(path: Path, text: str) -> dict[str, Any] | None:
    try:
        chart = json.loads(text)
    except (json.JSONDecodeError, TypeError, ValueError) as error:
        return _unreadable(path, "json", str(error))
    # Local replay files also use JSON and may have a schema_version and keys,
    # but their event stream is not a chart. Do not list them as broken charts.
    if isinstance(chart, dict) and isinstance(chart.get("events"), list) and "hit_objects" not in chart:
        return None
    try:
        if not isinstance(chart, dict) or chart.get("schema_version") != 1:
            raise ValueError("expected schema_version 1")
        metadata = chart.get("metadata", {})
        if not isinstance(metadata, dict):
            raise ValueError("metadata must be an object")
        keys = chart.get("keys")
        if not isinstance(keys, int) or not 1 <= keys <= 18:
            raise ValueError("keys must be between 1 and 18")
        objects = chart.get("hit_objects")
        if not isinstance(objects, list):
            raise ValueError("hit_objects must be an array")
        if not objects:
            raise ValueError("chart has no readable hit objects")
        for obj in objects:
            if not isinstance(obj, dict) or not isinstance(obj.get("column"), int) or not 0 <= obj["column"] < keys:
                raise ValueError("invalid hit_objects entry")
        title = str(metadata.get("title") or path.parent.name or path.stem)
        artist = str(metadata.get("artist") or "")
        difficulty = str(metadata.get("version") or path.stem)
        mapper = str(metadata.get("creator") or "")
    except (TypeError, ValueError) as error:
        return _unreadable(path, "json", str(error))
    return _row(
        path,
        title=title,
        artist=artist,
        mapper=mapper,
        difficulty=difficulty,
        keys=keys,
        format="json",
        warnings=[],
    )


def _chart_rows(path: Path) -> list[dict[str, Any]]:
    format_name = {".osu": "osu", ".sm": "sm", ".json": "json"}[path.suffix.lower()]
    try:
        text = _read(path)
    except (OSError, UnicodeError, ValueError) as error:
        return [_unreadable(path, format_name, str(error))]
    if format_name == "osu":
        return [_osu(path, text)]
    if format_name == "sm":
        return _sm(path, text)
    row = _json(path, text)
    return [row] if row is not None else []


def scan_root(root: str | Path) -> list[dict[str, Any]]:
    """Scan supported charts under one folder and return one record per difficulty."""
    directory = Path(root).expanduser().resolve()
    if not directory.is_dir():
        raise NotADirectoryError(f"library root is not a directory: {directory}")
    paths = sorted(
        (path for path in directory.rglob("*") if path.is_file() and path.suffix.lower() in SUPPORTED_SUFFIXES),
        key=lambda path: str(path).casefold(),
    )
    return [row for path in paths for row in _chart_rows(path)]


def scan_roots(roots: list[str | Path]) -> list[dict[str, Any]]:
    """Scan multiple independent folder roots without moving or copying user files."""
    rows = []
    seen: set[str] = set()
    for root in roots:
        for row in scan_root(root):
            if row["chart_path"] not in seen:
                seen.add(row["chart_path"])
                rows.append(row)
    return sorted(rows, key=lambda row: (row["title"].casefold(), row["difficulty"].casefold(), row["chart_path"].casefold()))
