#!/usr/bin/env python3
"""Add local Mania chart folders to the saved library or rescan that library."""

from __future__ import annotations

import argparse
import json
import sys
from pathlib import Path

from tools.song_library.store import LibraryStore


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    commands = parser.add_subparsers(dest="command", required=True)
    scan = commands.add_parser("scan", help="save chart folders and index the library")
    scan.add_argument("roots", type=Path, nargs="*", help="chart folders to add to the saved library")
    scan.add_argument("--rescan", action="store_true", help="rescan saved folders without adding roots")
    scan.add_argument("--store", type=Path, help="use this settings file instead of the UI's default")
    scan.add_argument("--json", action="store_true", help="print chart records as JSON")
    args = parser.parse_args(argv)

    if args.roots and args.rescan:
        parser.error("provide chart folders or --rescan, not both")
    if not args.roots and not args.rescan:
        parser.error("provide at least one chart folder or use --rescan")

    library_store = LibraryStore(args.store)
    try:
        if args.roots:
            library_store.add_roots(args.roots)
        snapshot = library_store.rescan()
    except (OSError, ValueError) as error:
        print(f"song-library: {error}", file=sys.stderr)
        return 2
    rows = snapshot["rows"]

    if args.json:
        print(json.dumps(rows, ensure_ascii=False, indent=2))
        return 0

    if not rows:
        print("No supported charts found in the saved library folders.")
        return 0
    groups: dict[str, list[dict[str, object]]] = {}
    for row in rows:
        groups.setdefault(row["song_id"], []).append(row)
    for difficulties in groups.values():
        song = difficulties[0]
        artist = f" — {song['artist']}" if song["artist"] else ""
        print(f"{song['title']}{artist}")
        for row in difficulties:
            keys = f"{row['keys']}K" if row["keys"] else "?K"
            mapper = f" · {row['mapper']}" if row["mapper"] else ""
            print(f"  {row['difficulty']} · {keys}{mapper}")
            print(f"    {row['chart_path']}")
            for notice in row["warnings"]:
                print(f"    Notice: {notice}")
    print(
        f"Indexed {len(groups)} song(s), {len(rows)} difficulty chart(s) "
        f"across {len(snapshot['roots'])} saved folder(s)."
    )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
