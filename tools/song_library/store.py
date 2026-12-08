"""Persist local chart-library roots and rescan their source files on demand."""

from __future__ import annotations

import json
import os
import threading
from pathlib import Path
from typing import Any

from .index import scan_root


def _default_path() -> Path:
    override = os.environ.get("MANIAFORGE_SONG_LIBRARY_FILE")
    if override:
        return Path(override).expanduser()
    data_home = Path(os.environ.get("XDG_DATA_HOME", Path.home() / ".local" / "share"))
    return data_home / "maniaforge" / "song-library.json"


_BUNDLED_SAMPLE_ROOT = Path(__file__).resolve().parent / "fixtures"


class LibraryStore:
    """A small root list; chart metadata is freshly read from the source folders."""

    def __init__(self, path: str | Path | None = None) -> None:
        self._use_bundled_samples = path is None
        self.path = Path(path).expanduser() if path is not None else _default_path()
        self._lock = threading.RLock()

    def _roots(self) -> list[str]:
        if not self.path.is_file():
            if self._use_bundled_samples and _BUNDLED_SAMPLE_ROOT.is_dir():
                return [str(_BUNDLED_SAMPLE_ROOT.resolve())]
            return []
        try:
            value = json.loads(self.path.read_text(encoding="utf-8"))
        except (OSError, json.JSONDecodeError) as error:
            raise ValueError(f"could not read song-library roots from {self.path}: {error}") from error
        roots = value.get("roots") if isinstance(value, dict) and value.get("version") == 1 else None
        if not isinstance(roots, list) or any(not isinstance(root, str) for root in roots):
            raise ValueError(f"invalid song-library root file: {self.path}")

        return roots

    def _save_roots(self, roots: list[str]) -> None:
        self.path.parent.mkdir(parents=True, exist_ok=True)
        temporary = self.path.with_name(self.path.name + ".tmp")
        try:
            temporary.write_text(
                json.dumps({"version": 1, "roots": roots}, ensure_ascii=False, indent=2) + "\n",
                encoding="utf-8",
            )
            temporary.replace(self.path)
        finally:
            temporary.unlink(missing_ok=True)

    def snapshot(self) -> dict[str, Any]:
        """Return current root status and chart rows, retaining missing roots for repair/removal."""
        with self._lock:
            roots = self._roots()
            root_status = [{"path": root, "exists": Path(root).is_dir()} for root in roots]
            rows = []
            for root in roots:
                if not Path(root).is_dir():
                    continue
                try:
                    rows.extend(scan_root(root))
                except OSError:
                    # A root can become inaccessible between checking it and walking it.
                    continue
            unique_rows = {
                (row["chart_path"], row.get("chart_index")): row
                for row in rows
            }
            return {
                "roots": root_status,
                "rows": sorted(
                    unique_rows.values(),
                    key=lambda row: (
                        row["title"].casefold(),
                        row["difficulty"].casefold(),
                        row["chart_path"].casefold(),
                    ),
                ),
            }

    def add_root(self, path: str | Path) -> dict[str, Any]:
        self.add_roots([path])
        return self.snapshot()

    def add_roots(self, paths: list[str | Path]) -> None:
        """Persist one or more valid roots without rescanning between additions."""
        normalized = []
        for path in paths:
            root = Path(path).expanduser().resolve()
            if not root.is_dir():
                raise NotADirectoryError(f"library root is not a directory: {root}")
            normalized.append(str(root))

        with self._lock:
            roots = self._roots()
            updated = list(roots)
            for root in normalized:
                if root not in updated:
                    updated.append(root)
            if updated != roots:
                self._save_roots(updated)

    def remove_root(self, path: str | Path) -> dict[str, Any]:
        """Forget a root only; source charts and audio are never modified."""
        root = str(Path(path).expanduser().resolve())
        with self._lock:
            roots = self._roots()
            remaining = [saved for saved in roots if saved != root]
            if remaining != roots:
                self._save_roots(remaining)
        return self.snapshot()

    def rescan(self) -> dict[str, Any]:
        """Rebuild metadata from the currently available source folders."""
        return self.snapshot()
