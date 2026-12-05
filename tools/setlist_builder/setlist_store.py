"""Small JSON store for local practice setlists."""

from __future__ import annotations

import hashlib
import json
import re
from pathlib import Path
from typing import Any

from tools.song_library.index import SUPPORTED_SUFFIXES, _chart_rows


TOOL_DIR = Path(__file__).resolve().parent
REPO_ROOT = TOOL_DIR.parents[1]
SAMPLE_PATH = TOOL_DIR / "fixtures" / "sample-setlist.json"
MAX_SETLIST_BYTES = 1024 * 1024


def _session_id(name: str) -> str:
    slug = re.sub(r"[^a-z0-9]+", "-", name.casefold()).strip("-") or "setlist"
    suffix = hashlib.sha256(name.casefold().encode("utf-8")).hexdigest()[:8]
    return f"{slug[:56]}-{suffix}"


def _chart_path(value: Any) -> Path:
    if not isinstance(value, str) or not value.strip() or len(value) > 4096:
        raise ValueError("each chart needs a path")
    path = Path(value.strip()).expanduser()
    if not path.is_absolute():
        path = REPO_ROOT / path
    return path.resolve()


def normalize_setlist(value: Any) -> dict[str, Any]:
    if not isinstance(value, dict):
        raise ValueError("setlist must be an object")
    name = value.get("name")
    charts = value.get("charts")
    if not isinstance(name, str) or not name.strip() or len(name.strip()) > 100:
        raise ValueError("setlist name must be 1–100 characters")
    if not isinstance(charts, list) or not charts:
        raise ValueError("setlist needs at least one chart")
    if len(charts) > 250:
        raise ValueError("setlist cannot contain more than 250 charts")
    normalized = []
    for row in charts:
        if not isinstance(row, dict):
            raise ValueError("each chart must be an object")
        path = _chart_path(row.get("path"))
        try:
            rate = float(row.get("rate", row.get("speed", 1)))
        except (TypeError, ValueError) as error:
            raise ValueError("chart speed must be a number") from error
        if not 0.5 <= rate <= 2.0:
            raise ValueError("chart speed must be between 0.5× and 2.0×")
        chart = {
            "path": str(path),
            "title": str(row.get("title") or path.stem)[:200],
            "artist": str(row.get("artist") or "")[:200],
            "difficulty": str(row.get("difficulty") or "")[:200],
            "rate": round(rate, 2),
        }
        normalized.append(chart)
    return {"name": name.strip(), "charts": normalized}


def setlist_path(name: str, storage_dir: str | Path) -> Path:
    if not isinstance(name, str) or not name.strip():
        raise ValueError("setlist name is required")
    return Path(storage_dir) / f"{_session_id(name.strip())}.json"


def _resolve_row(row: dict[str, Any]) -> dict[str, Any]:
    path = _chart_path(row.get("path"))
    result = {**row, "path": str(path), "missing": not path.is_file()}
    if path.is_file() and path.suffix.lower() in SUPPORTED_SUFFIXES:
        for metadata in _chart_rows(path):
            if metadata.get("chart_path") == str(path):
                result.update({
                    "title": result.get("title") or metadata.get("title") or path.stem,
                    "artist": result.get("artist") or metadata.get("artist", ""),
                    "difficulty": result.get("difficulty") or metadata.get("difficulty", ""),
                    "keys": metadata.get("keys"),
                    "audio_path": metadata.get("audio_path"),
                    "audio_exists": metadata.get("audio_exists", False),
                })
                break
    return result


def read_setlist(path: str | Path) -> dict[str, Any]:
    source = Path(path)
    data = source.read_bytes()
    if len(data) > MAX_SETLIST_BYTES:
        raise ValueError("setlist file is too large")
    value = normalize_setlist(json.loads(data.decode("utf-8")))
    value["charts"] = [_resolve_row(row) for row in value["charts"]]
    return value


def save_setlist(value: Any, storage_dir: str | Path) -> dict[str, Any]:
    setlist = normalize_setlist(value)
    destination = setlist_path(setlist["name"], storage_dir)
    destination.parent.mkdir(parents=True, exist_ok=True)
    temporary = destination.with_suffix(".json.tmp")
    temporary.write_text(json.dumps(setlist, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
    temporary.replace(destination)
    return {**setlist, "charts": [_resolve_row(row) for row in setlist["charts"]]}


def list_setlists(storage_dir: str | Path) -> list[dict[str, Any]]:
    directory = Path(storage_dir)
    rows = []
    if directory.is_dir():
        for path in sorted(directory.glob("*.json"), key=lambda item: item.name.casefold()):
            try:
                item = read_setlist(path)
            except (OSError, ValueError, json.JSONDecodeError):
                continue
            rows.append({"id": _session_id(item["name"]), **item})
    if SAMPLE_PATH.is_file():
        sample = read_setlist(SAMPLE_PATH)
        sample["sample"] = True
        rows = [row for row in rows if row["name"].casefold() != sample["name"].casefold()]
        rows.insert(0, {"id": "sample", **sample})
    return rows


def get_setlist(name: str, storage_dir: str | Path) -> dict[str, Any] | None:
    if name == "sample":
        return read_setlist(SAMPLE_PATH)
    for row in list_setlists(storage_dir):
        if row.get("id") == name or row["name"].casefold() == name.casefold():
            return {key: value for key, value in row.items() if key != "id"}
    return None


def browse_folder(value: str | Path) -> dict[str, Any]:
    folder = Path(value).expanduser().resolve()
    if not folder.is_dir():
        raise NotADirectoryError(f"folder not found: {folder}")
    directories = []
    files = []
    try:
        children = sorted(folder.iterdir(), key=lambda path: (not path.is_dir(), path.name.casefold()))
        for child in children:
            if child.is_dir():
                directories.append({"type": "directory", "name": child.name, "path": str(child.resolve())})
            elif child.suffix.lower() in SUPPORTED_SUFFIXES:
                for row in _chart_rows(child):
                    files.append({
                        "type": "chart",
                        "name": row.get("difficulty") or child.name,
                        "path": row["chart_path"],
                        "title": row.get("title", child.stem),
                        "artist": row.get("artist", ""),
                        "difficulty": row.get("difficulty", ""),
                        "keys": row.get("keys"),
                        "format": row.get("format"),
                        "audio_path": row.get("audio_path"),
                        "audio_exists": row.get("audio_exists", False),
                        "warnings": row.get("warnings", []),
                    })
    except PermissionError as error:
        raise PermissionError(f"cannot read folder: {folder}") from error
    parent = str(folder.parent) if folder.parent != folder else None
    return {"path": str(folder), "parents": parent, "entries": directories + files}
