#!/usr/bin/env python3
"""将本地 Mania 谱面目录加入曲库，或重新扫描已保存的目录。

导入和管理 LRC 歌词请启动曲库网页，并在歌曲详情中操作。
"""

from __future__ import annotations

import argparse
import json
import sys
from pathlib import Path

from tools.song_library.store import LibraryStore


class ChineseArgumentParser(argparse.ArgumentParser):
    def format_usage(self) -> str:
        return super().format_usage().replace("usage: ", "用法：", 1)

    def format_help(self) -> str:
        return super().format_help().replace("usage: ", "用法：", 1)


def main(argv: list[str] | None = None) -> int:
    parser = ChineseArgumentParser(
        description=__doc__,
        usage="%(prog)s [选项] {scan} ...",
        add_help=False,
    )
    parser._positionals.title = "位置参数"
    parser._optionals.title = "选项"
    parser.add_argument("-h", "--help", action="help", help="显示此帮助信息并退出")
    commands = parser.add_subparsers(dest="command", required=True)
    scan = commands.add_parser(
        "scan",
        help="添加谱面目录并扫描曲库",
        usage="%(prog)s [选项] [目录 ...]",
        add_help=False,
    )
    scan._positionals.title = "位置参数"
    scan._optionals.title = "选项"
    scan.add_argument("-h", "--help", action="help", help="显示此帮助信息并退出")
    scan.add_argument("roots", type=Path, nargs="*", metavar="目录", help="要加入曲库的谱面目录")
    scan.add_argument("--rescan", action="store_true", help="不添加目录，只重新扫描已保存的目录")
    scan.add_argument("--store", type=Path, help="使用指定的设置文件，而非界面的默认文件")
    scan.add_argument("--json", action="store_true", help="以 JSON 输出谱面记录")
    args = parser.parse_args(argv)

    if args.roots and args.rescan:
        parser.error("请提供谱面目录，或使用 --rescan；两者不能同时使用")
    if not args.roots and not args.rescan:
        parser.error("请至少提供一个谱面目录，或使用 --rescan")

    library_store = LibraryStore(args.store)
    try:
        if args.roots:
            library_store.add_roots(args.roots)
        snapshot = library_store.rescan()
    except (OSError, ValueError) as error:
        print(f"曲库扫描失败：{error}", file=sys.stderr)
        return 2
    rows = snapshot["rows"]

    if args.json:
        print(json.dumps(rows, ensure_ascii=False, indent=2))
        return 0

    if not rows:
        print("已保存的曲库目录中没有找到支持的谱面。")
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
            mapper = f" · 谱师：{row['mapper']}" if row["mapper"] else ""
            print(f"  {row['difficulty']} · {keys}{mapper}")
            print(f"    {row['chart_path']}")
            for notice in row["warnings"]:
                print(f"    提示：{notice}")
    print(
        f"已扫描 {len(groups)} 首歌曲、{len(rows)} 张难度谱面，"
        f"共检查 {len(snapshot['roots'])} 个已保存目录。"
    )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
