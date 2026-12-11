"""ManiaForge 本地个人记录的 JSON 存储。"""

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
        raise ValueError(f"{label} 必须是数字") from error
    if not number >= minimum or number == float("inf") or number != number:
        raise ValueError(f"{label} 必须大于等于 {minimum}")
    return number


def _chart_id(chart: dict[str, Any]) -> str:
    identity = [
        str(chart.get("artist", "")),
        str(chart.get("title", "Untitled Mania chart")),
        str(chart.get("difficulty", "Mania")),
        int(_number(chart.get("keys", 0), "谱面轨道数")),
        int(_number(chart.get("objects", 0), "谱面音符数")),
        int(_number(chart.get("duration_ms", 0), "谱面时长")),
    ]
    value = 2166136261
    for byte in json.dumps(identity, ensure_ascii=False, separators=(",", ":")).encode("utf-8"):
        value = ((value ^ byte) * 16777619) & 0xFFFFFFFF
    return f"chart-{value:08x}"


def _is_practice(raw: dict[str, Any]) -> bool:
    if "practice" in raw:
        return raw["practice"] is True
    return str(raw.get("score_mode") or raw.get("scoring_mode") or SCORE_MODE) == SCORE_MODE


def normalize_play(raw: dict[str, Any]) -> dict[str, Any]:
    """Convert a GhostRace card or normalized record to the store schema."""
    if not isinstance(raw, dict):
        raise ValueError("每局成绩都必须是 JSON 对象")
    chart = raw.get("chart")
    player = raw.get("player")
    if not isinstance(chart, dict):
        raise ValueError("成绩缺少谱面信息")
    if not isinstance(player, dict):
        player = raw
    normalized_chart = {
        "title": str(chart.get("title") or "Untitled Mania chart"),
        "artist": str(chart.get("artist") or ""),
        "difficulty": str(chart.get("difficulty") or "Mania"),
        "keys": int(_number(chart.get("keys"), "谱面轨道数", 1)),
        "objects": int(_number(chart.get("objects"), "谱面音符数", 1)),
        "duration_ms": int(_number(chart.get("duration_ms", 0), "谱面时长")),
    }
    if normalized_chart["keys"] > 18:
        raise ValueError("谱面轨道数必须在 1 到 18 之间")
    rate = _number(raw.get("rate", 1), "练习速度", 0.01)
    score = _number(player.get("score"), "得分")
    accuracy = _number(player.get("accuracy"), "准确率")
    if accuracy > 1:
        raise ValueError("准确率必须在 0 到 1 之间")
    combo = int(_number(player.get("combo"), "最高连击"))
    played_at = raw.get("played_at") or raw.get("timestamp") or datetime.now(timezone.utc).isoformat()
    if not isinstance(played_at, str):
        raise ValueError("成绩时间必须是 ISO 时间戳字符串")
    try:
        datetime.fromisoformat(played_at.replace("Z", "+00:00"))
    except ValueError as error:
        raise ValueError("成绩时间必须是 ISO 时间戳字符串") from error
    score_mode = str(raw.get("score_mode") or raw.get("scoring_mode") or SCORE_MODE)
    normalized = {
        "schema_version": 1,
        "chart_id": str(raw.get("chart_id") or _chart_id(normalized_chart)),
        "chart": normalized_chart,
        "practice": _is_practice(raw),
        "rate": rate,
        "score_mode": score_mode,
        "score": score,
        "accuracy": accuracy,
        "combo": combo,
        "played_at": played_at,
    }
    # Score history and the practice library share this file. Keep its stable
    # library identity when the practice-records view rewrites an existing play.
    song_id = raw.get("song_id")
    if song_id is not None and str(song_id).strip():
        normalized["song_id"] = str(song_id).strip()
    return normalized


def read_records(path: str | Path | None = None) -> list[dict[str, Any]]:
    records_path = _store_path(path)
    if not records_path.exists():
        return []
    value = json.loads(records_path.read_text(encoding="utf-8"))
    if not isinstance(value, list):
        raise ValueError("个人记录文件必须包含 JSON 数组")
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
        raise ValueError("成绩列表必须是 JSON 数组")
    imported = [normalize_play(play) for play in plays]
    records = read_records(path)
    records.extend(imported)
    _write_records(records, path)
    return imported


def best_score(records: list[dict[str, Any]], play: dict[str, Any]) -> dict[str, Any] | None:
    """Return the highest score for the same chart, type, rate, and scoring mode."""
    candidate = normalize_play(play)
    matching = [record for record in records if (
        record.get("chart_id") == candidate["chart_id"]
        and _is_practice(record) == candidate["practice"]
        and record.get("score_mode", SCORE_MODE) == candidate["score_mode"]
        and float(record.get("rate", 1)) == candidate["rate"]
    )]
    return max(matching, key=lambda record: (record["score"], record["accuracy"], record["combo"])) if matching else None
