#!/usr/bin/env python3
"""查看 ManiaForge 本机成绩历史，或启动成绩历史页面。"""

from __future__ import annotations

import argparse
import json
from datetime import datetime

from tools.score_history.serve import serve
from tools.score_history.store import query_records


class ChineseArgumentParser(argparse.ArgumentParser):
    def format_usage(self) -> str:
        return super().format_usage().replace("usage: ", "用法：", 1)

    def format_help(self) -> str:
        return super().format_help().replace("usage: ", "用法：", 1)


def main(argv: list[str] | None = None) -> int:
    parser = ChineseArgumentParser(description=__doc__, add_help=False)
    parser._positionals.title = "命令"
    parser._optionals.title = "选项"
    parser.add_argument("-h", "--help", action="help", help="显示此帮助信息并退出")
    commands = parser.add_subparsers(dest="command", required=True)
    listing = commands.add_parser("list", help="筛选并查看成绩历史", add_help=False)
    listing._optionals.title = "筛选条件"
    listing.add_argument("-h", "--help", action="help", help="显示此帮助信息并退出")
    listing.add_argument("--song", metavar="关键词", help="按歌曲标题、谱师或歌曲编号筛选")
    listing.add_argument("--difficulty", metavar="难度", help="按难度筛选")
    listing.add_argument("--from", dest="date_from", metavar="日期", help="起始日期（YYYY-MM-DD）")
    listing.add_argument("--to", dest="date_to", metavar="日期", help="结束日期（YYYY-MM-DD）")
    listing.add_argument("--json", action="store_true", help="以 JSON 输出成绩和趋势")
    server = commands.add_parser("serve", help="启动成绩历史网页", add_help=False)
    server._optionals.title = "选项"
    server.add_argument("-h", "--help", action="help", help="显示此帮助信息并退出")
    server.add_argument("--host", metavar="地址", default="127.0.0.1", help="监听地址（默认仅本机可访问）")
    server.add_argument("--port", metavar="端口", type=int, default=8769, help="HTTP 端口（默认 8769）")
    args = parser.parse_args(argv)

    if args.command == "serve":
        serve(args.host, args.port)
        return 0
    result = query_records(song=args.song, difficulty=args.difficulty, date_from=args.date_from, date_to=args.date_to)
    if args.json:
        print(json.dumps(result, ensure_ascii=False, indent=2))
    elif not result["records"]:
        print("没有符合条件的成绩记录。")
    else:
        print(f"找到 {len(result['records'])} 局成绩。")
        for play in result["records"]:
            chart = play["chart"]
            played_at = datetime.fromisoformat(play["played_at"].replace("Z", "+00:00")).astimezone().strftime("%Y-%m-%d %H:%M")
            print(f"{played_at} · {chart['artist']} · {chart['title']} · {chart['difficulty']} · {play['score']:,.0f} 分 · {play['accuracy'] * 100:.2f}% · {play['combo']} 连击")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
