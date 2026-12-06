"""ManiaForge 本地输入偏移设置读写。"""

from __future__ import annotations

import json
import math
import os
import tempfile
from pathlib import Path


def settings_path() -> Path:
    configured = os.environ.get("MANIAFORGE_SETTINGS_PATH")
    if configured:
        return Path(configured)
    config_home = os.environ.get("XDG_CONFIG_HOME")
    if config_home:
        return Path(config_home) / "maniaforge" / "settings.json"
    appdata = os.environ.get("APPDATA")
    if appdata:
        return Path(appdata) / "ManiaForge" / "settings.json"
    home = os.environ.get("HOME")
    if not home:
        raise RuntimeError("请设置 MANIAFORGE_SETTINGS_PATH 或用户配置目录")
    return Path(home) / ".config" / "maniaforge" / "settings.json"


def read_preferences() -> dict:
    try:
        preferences = json.loads(settings_path().read_text(encoding="utf-8"))
    except FileNotFoundError:
        preferences = {}
    if not isinstance(preferences, dict):
        raise ValueError("ManiaForge 设置必须是 JSON 对象")
    version = preferences.get("schema_version", 1)
    if isinstance(version, bool) or not isinstance(version, int) or version != 1:
        raise ValueError("ManiaForge 设置版本无效")
    preferences.setdefault("schema_version", 1)
    preferences.setdefault("timing_offset_ms", 0.0)
    preferences.setdefault("previous_timing_offset_ms", 0.0)
    for name in ("timing_offset_ms", "previous_timing_offset_ms"):
        value = preferences[name]
        if isinstance(value, bool) or not isinstance(value, (int, float)) or not math.isfinite(value):
            raise ValueError(f"{name} 必须是有限毫秒数")
        preferences[name] = float(value)
    return preferences


def write_preferences(preferences: dict) -> None:
    if not isinstance(preferences, dict):
        raise ValueError("ManiaForge 设置必须是 JSON 对象")
    path = settings_path()
    path.parent.mkdir(parents=True, exist_ok=True)
    temporary = None
    try:
        with tempfile.NamedTemporaryFile(
            mode="w", encoding="utf-8", dir=path.parent,
            prefix="settings-", suffix=".tmp", delete=False,
        ) as stream:
            temporary = Path(stream.name)
            json.dump(preferences, stream, ensure_ascii=False, indent=2)
            stream.write("\n")
        os.replace(temporary, path)
    finally:
        if temporary is not None:
            temporary.unlink(missing_ok=True)
