#!/usr/bin/env python3
"""Scan local folders for Mania charts and print a searchable-library index."""

from __future__ import annotations

import argparse
import json
import sys
from pathlib import Path

from tools.song_library.index import scan_root


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    commands = parser.add_subparsers(dest="command", required=True)
    scan = commands.add_parser("scan", help="index supported charts under a folder")
    scan.add_argument("root", type=Path, help="chart folder to scan")
    scan.add_argument("--json", action="store_true", help="print chart records as JSON")
    args = parser.parse_args(argv)

    try:
        rows = scan_root(args.root)
    except (OSError, ValueError) as error:
        print(f"song-library: {error}", file=sys.stderr)
        return 2

    if args.json:
        print(json.dumps(rows, ensure_ascii=False, indent=2))
        return 0

    if not rows:
        print(f"No supported charts found under {args.root.expanduser().resolve()}")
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
    print(f"Indexed {len(groups)} song(s), {len(rows)} difficulty chart(s).")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
