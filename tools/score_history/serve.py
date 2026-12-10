#!/usr/bin/env python3
"""启动 ManiaForge 本机成绩历史页及 JSON API。"""

from __future__ import annotations

import json
import argparse
from functools import partial
from http.server import SimpleHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path
from urllib.parse import parse_qs, urlsplit

from tools.score_history.store import import_results, query_records, read_records, save_result


TOOL_DIR = Path(__file__).resolve().parent


class ScoreHistoryHandler(SimpleHTTPRequestHandler):
    def __init__(self, *args, **kwargs):
        super().__init__(*args, directory=str(TOOL_DIR), **kwargs)

    def do_GET(self) -> None:
        route = urlsplit(self.path).path
        if route not in {"/api/history", "/api/summary", "/api/records"}:
            return super().do_GET()
        query = parse_qs(urlsplit(self.path).query, keep_blank_values=True)
        try:
            result = query_records(
                song=_single(query, "song"),
                song_id=_single(query, "song_id"),
                chart_id=_single(query, "chart_id"),
                difficulty=_single(query, "difficulty"),
                date_from=_single(query, "from"),
                date_to=_single(query, "to"),
            )
            if route == "/api/history":
                payload = {"records": result["records"]}
            elif route == "/api/summary":
                payload = {key: result[key] for key in ("best", "recent", "trend")}
            else:
                payload = result
            self._json_response(200, payload)
        except (OSError, ValueError) as error:
            self._json_response(400, {"error": str(error)})

    def do_POST(self) -> None:
        route = urlsplit(self.path).path
        if route not in {"/api/results", "/api/import"}:
            self._json_response(404, {"error": "未知的 API 路径。"})
            return
        try:
            length = int(self.headers.get("Content-Length", "0"))
            if length <= 0 or length > 2_000_000:
                raise ValueError("请求内容大小须在 1 字节至 2 MB 之间")
            body = json.loads(self.rfile.read(length))
            if not isinstance(body, dict):
                raise ValueError("请求内容必须是 JSON 对象")
            if route == "/api/import":
                imported = import_results(body.get("plays", []))
                self._json_response(200, {"imported": len(imported), "plays": imported})
            else:
                result = save_result(body["play"])
                self._json_response(201, {"play": result})
        except (KeyError, TypeError, ValueError, json.JSONDecodeError) as error:
            self._json_response(400, {"error": str(error)})
        except OSError as error:
            self._json_response(500, {"error": str(error)})

    def _json_response(self, status: int, payload: object) -> None:
        encoded = json.dumps(payload, ensure_ascii=False).encode("utf-8")
        self.send_response(status)
        self.send_header("Content-Type", "application/json; charset=utf-8")
        self.send_header("Content-Length", str(len(encoded)))
        self.send_header("Cache-Control", "no-store")
        self.end_headers()
        self.wfile.write(encoded)


def _single(query: dict[str, list[str]], key: str) -> str | None:
    values = query.get(key, [])
    if len(values) > 1:
        raise ValueError(f"{key} 筛选条件只能出现一次")
    return values[0] or None if values else None


def serve(host: str = "127.0.0.1", port: int = 8769) -> None:
    server = ThreadingHTTPServer((host, port), partial(ScoreHistoryHandler))
    print(f"ManiaForge 成绩历史已启动：http://{host}:{server.server_port}/")
    print("按 Ctrl+C 停止服务。")
    try:
        server.serve_forever()
    except KeyboardInterrupt:
        pass
    finally:
        server.server_close()


def save_play(play: dict) -> dict:
    """供现有练习播放器结算入口调用的兼容函数。"""
    return save_result(play)


def main() -> None:
    parser = argparse.ArgumentParser(
        description=__doc__,
        usage="用法：%(prog)s [--host 地址] [--port 端口]",
        add_help=False,
    )
    parser._optionals.title = "选项"
    parser.add_argument("-h", "--help", action="help", help="显示此帮助信息并退出")
    parser.add_argument("--host", metavar="地址", default="127.0.0.1", help="监听地址（默认仅本机可访问）")
    parser.add_argument("--port", metavar="端口", type=int, default=8769, help="HTTP 端口（默认 8769）")
    args = parser.parse_args()
    serve(args.host, args.port)


if __name__ == "__main__":
    main()

