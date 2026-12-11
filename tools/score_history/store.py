"""ManiaForge 本机成绩历史 JSON 存储与查询。"""

from __future__ import annotations

import json
import os
import hashlib
import unicodedata
from datetime import date, datetime, time, timezone
from pathlib import Path
from threading import RLock
from typing import Any

from tools.personal_records.store import normalize_play


_LOCK = RLock()


def _store_path(path: str | Path | None = None) -> Path:
    if path is not None:
        return Path(path)
    configured = os.environ.get("MANIAFORGE_SCORE_HISTORY_FILE")
    if configured:
        return Path(configured)
    records_file = os.environ.get("MANIAFORGE_RECORDS_FILE")
    if records_file:
        return Path(records_file)
    data_home = Path(os.environ.get("XDG_DATA_HOME", Path.home() / ".local" / "share"))
    return data_home / "maniaforge" / "personal-records.json"


def _timestamp(value: str) -> datetime:
    parsed = datetime.fromisoformat(value.replace("Z", "+00:00"))
    if parsed.tzinfo is None:
        parsed = parsed.replace(tzinfo=timezone.utc)
    return parsed.astimezone(timezone.utc)


def normalize_result(raw: dict[str, Any]) -> dict[str, Any]:
    """校验结算成绩并标准化时间戳，兼容练习播放器的成绩卡。"""
    result = normalize_play(raw)
    result["played_at"] = _timestamp(result["played_at"]).isoformat().replace("+00:00", "Z")
    chart = result["chart"]
    identity = "\0".join(unicodedata.normalize("NFKC", value).strip().casefold() for value in (chart["artist"], chart["title"]))
    result["song_id"] = str(raw.get("song_id") or hashlib.sha256(identity.encode("utf-8")).hexdigest()[:16])
    result["chart_title"] = chart["title"]
    result["chart_artist"] = chart["artist"]
    return result


def read_records(path: str | Path | None = None) -> list[dict[str, Any]]:
    records_path = _store_path(path)
    with _LOCK:
        if not records_path.exists():
            return []
        value = json.loads(records_path.read_text(encoding="utf-8"))
    if not isinstance(value, list):
        raise ValueError("成绩历史文件必须包含 JSON 数组")
    return [normalize_result(record) for record in value]


def _write_records(records: list[dict[str, Any]], path: str | Path | None = None) -> None:
    records_path = _store_path(path)
    records_path.parent.mkdir(parents=True, exist_ok=True)
    temporary = records_path.with_suffix(records_path.suffix + ".tmp")
    temporary.write_text(json.dumps(records, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
    temporary.replace(records_path)


def save_result(raw: dict[str, Any], path: str | Path | None = None) -> dict[str, Any]:
    result = normalize_result(raw)
    records_path = _store_path(path)
    with _LOCK:
        records = read_records(records_path)
        records.append(result)
        _write_records(records, records_path)
    return result


def import_results(raw_results: list[dict[str, Any]], path: str | Path | None = None) -> list[dict[str, Any]]:
    if not isinstance(raw_results, list):
        raise ValueError("成绩列表必须是 JSON 数组")
    imported = [normalize_result(result) for result in raw_results]
    records_path = _store_path(path)
    with _LOCK:
        records = read_records(records_path)
        records.extend(imported)
        _write_records(records, records_path)
    return imported


def _date_boundary(value: str | None, end: bool = False) -> datetime | None:
    if not value:
        return None
    try:
        parsed = date.fromisoformat(value) if len(value) == 10 else _timestamp(value)
    except ValueError as error:
        raise ValueError("日期筛选须使用 YYYY-MM-DD 或 ISO 时间戳") from error
    if isinstance(parsed, date) and not isinstance(parsed, datetime):
        parsed = datetime.combine(parsed, time.max if end else time.min, timezone.utc)
    elif parsed.tzinfo is None:
        parsed = parsed.replace(tzinfo=timezone.utc)
    return parsed.astimezone(timezone.utc)


def query_records(
    records: list[dict[str, Any]] | None = None,
    *,
    song: str | None = None,
    song_id: str | None = None,
    chart_id: str | None = None,
    difficulty: str | None = None,
    date_from: str | None = None,
    date_to: str | None = None,
    path: str | Path | None = None,
) -> dict[str, Any]:
    """返回匹配成绩、当前最高分、最近成绩及按时间排序的趋势点。"""
    source = read_records(path) if records is None else [normalize_result(record) for record in records]
    start = _date_boundary(date_from)
    finish = _date_boundary(date_to, end=True)
    song_filter = (song or "").casefold()
    selected = []
    for record in source:
        chart = record["chart"]
        identity = record.get("song_id") or record["chart_id"]
        if chart_id and record["chart_id"] != chart_id:
            continue
        if song_id and identity != song_id:
            continue
        if song_filter and song_filter not in " ".join((identity, record["chart_id"], chart["title"], chart["artist"])).casefold():
            continue
        if difficulty and chart["difficulty"].casefold() != difficulty.casefold():
            continue
        played = _timestamp(record["played_at"])
        if start and played < start:
            continue
        if finish and played > finish:
            continue
        selected.append(record)

    chronological = sorted(selected, key=lambda record: _timestamp(record["played_at"]))
    recent = chronological[-1] if chronological else None
    best = max(chronological, key=lambda record: (record["score"], record["accuracy"], record["combo"])) if chronological else None
    return {
        "records": list(reversed(chronological)),
        "best": best,
        "recent": recent,
        "trend": [
            {"played_at": record["played_at"], "score": record["score"], "accuracy": record["accuracy"], "combo": record["combo"]}
            for record in chronological
        ],
    }

