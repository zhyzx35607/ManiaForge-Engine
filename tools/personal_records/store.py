"""Small JSON store for local ManiaForge personal records."""

from __future__ import annotations

import json
import os
from datetime import datetime, timezone
from pathlib import Path
from typing import Any


SCORE_MODE = "maniaforge-practice-v1"


def _store_path(path: str | Path | None = None) -> Path:
    if path is not None:
        return Path(path)
    configured = os.environ.get("MANIAFORGE_RECORDS_FILE")
    if configured:
        return Path(configured)
    data_home = Path(os.environ.get("XDG_DATA_HOME", Path.home() / ".local" / "share"))
    return data_home / "maniaforge" / "personal-records.json"


def _number(value: Any, label: str, minimum: float = 0) -> float:
    try:
        number = float(value)
    except (TypeError, ValueError) as error:
        raise ValueError(f"{label} must be a number") from error
    if not number >= minimum or number == float("inf") or number != number:
        raise ValueError(f"{label} must be at least {minimum}")
    return number


def _chart_id(chart: dict[str, Any]) -> str:
    identity = [
        str(chart.get("artist", "")),
        str(chart.get("title", "Untitled Mania chart")),
        str(chart.get("difficulty", "Mania")),
        int(_number(chart.get("keys", 0), "chart keys")),
        int(_number(chart.get("objects", 0), "chart objects")),
        int(_number(chart.get("duration_ms", 0), "chart duration")),
    ]
    value = 2166136261
    for byte in json.dumps(identity, ensure_ascii=False, separators=(",", ":")).encode("utf-8"):
        value = ((value ^ byte) * 16777619) & 0xFFFFFFFF
    return f"chart-{value:08x}"


def normalize_play(raw: dict[str, Any]) -> dict[str, Any]:
    """Convert a GhostRace card or normalized record to the store schema."""
    if not isinstance(raw, dict):
        raise ValueError("each imported play must be a JSON object")
    chart = raw.get("chart")
    player = raw.get("player")
    if not isinstance(chart, dict):
        raise ValueError("play is missing chart details")
    if not isinstance(player, dict):
        player = raw
    normalized_chart = {
        "title": str(chart.get("title") or "Untitled Mania chart"),
        "artist": str(chart.get("artist") or ""),
        "difficulty": str(chart.get("difficulty") or "Mania"),
        "keys": int(_number(chart.get("keys"), "chart keys", 1)),
        "objects": int(_number(chart.get("objects"), "chart objects", 1)),
        "duration_ms": int(_number(chart.get("duration_ms", 0), "chart duration")),
    }
    if normalized_chart["keys"] > 18:
        raise ValueError("chart keys must be between 1 and 18")
    rate = _number(raw.get("rate", 1), "rate", 0.01)
    score = _number(player.get("score"), "score")
    accuracy = _number(player.get("accuracy"), "accuracy")
    if accuracy > 1:
        raise ValueError("accuracy must be between 0 and 1")
    combo = int(_number(player.get("combo"), "combo"))
    played_at = raw.get("played_at") or raw.get("timestamp") or datetime.now(timezone.utc).isoformat()
    if not isinstance(played_at, str):
        raise ValueError("played_at must be an ISO timestamp string")
    try:
        datetime.fromisoformat(played_at.replace("Z", "+00:00"))
    except ValueError as error:
        raise ValueError("played_at must be an ISO timestamp string") from error
    return {
        "schema_version": 1,
        "chart_id": str(raw.get("chart_id") or _chart_id(normalized_chart)),
        "chart": normalized_chart,
        "rate": rate,
        "score_mode": str(raw.get("score_mode") or SCORE_MODE),
        "score": score,
        "accuracy": accuracy,
        "combo": combo,
        "played_at": played_at,
    }


def read_records(path: str | Path | None = None) -> list[dict[str, Any]]:
    records_path = _store_path(path)
    if not records_path.exists():
        return []
    value = json.loads(records_path.read_text(encoding="utf-8"))
    if not isinstance(value, list):
        raise ValueError("personal records file must contain a JSON array")
    return [normalize_play(play) for play in value]


def _write_records(records: list[dict[str, Any]], path: str | Path | None = None) -> None:
    records_path = _store_path(path)
    records_path.parent.mkdir(parents=True, exist_ok=True)
    temporary = records_path.with_suffix(records_path.suffix + ".tmp")
    temporary.write_text(json.dumps(records, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
    temporary.replace(records_path)


def save_play(play: dict[str, Any], path: str | Path | None = None) -> dict[str, Any]:
    canonical = normalize_play(play)
    records = read_records(path)
    records.append(canonical)
    _write_records(records, path)
    return canonical


def import_plays(plays: list[dict[str, Any]], path: str | Path | None = None) -> list[dict[str, Any]]:
    if not isinstance(plays, list):
        raise ValueError("plays must be a JSON array")
    imported = [normalize_play(play) for play in plays]
    records = read_records(path)
    records.extend(imported)
    _write_records(records, path)
    return imported


def best_score(records: list[dict[str, Any]], play: dict[str, Any]) -> dict[str, Any] | None:
    """Return the highest score in the same chart, rate, and scoring mode."""
    candidate = normalize_play(play)
    matching = [record for record in records if (
        record.get("chart_id") == candidate["chart_id"]
        and record.get("score_mode", SCORE_MODE) == candidate["score_mode"]
        and float(record.get("rate", 1)) == candidate["rate"]
    )]
    return max(matching, key=lambda record: (record["score"], record["accuracy"], record["combo"])) if matching else None
