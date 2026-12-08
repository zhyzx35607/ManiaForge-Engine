#!/usr/bin/env python3
"""启动本地个人记录页并提供成绩 API。"""

from __future__ import annotations

import argparse
import json
from functools import partial
from http.server import SimpleHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path
from urllib.parse import urlsplit

from store import import_plays, read_records, save_play


TOOL_DIR = Path(__file__).resolve().parent


class RecordsHandler(SimpleHTTPRequestHandler):
    def __init__(self, *args, **kwargs):
        super().__init__(*args, directory=str(TOOL_DIR), **kwargs)

    def do_GET(self) -> None:
        if urlsplit(self.path).path != "/api/records":
            return super().do_GET()
        try:
            self._json_response(200, read_records())
        except (OSError, ValueError) as error:
            self._json_response(500, {"error": str(error)})

    def do_POST(self) -> None:
        route = urlsplit(self.path).path
        if route not in {"/api/import", "/api/results"}:
            self._json_response(404, {"error": "未知的 API 路径。"})
            return
        try:
            length = int(self.headers.get("Content-Length", "0"))
            if length <= 0 or length > 2_000_000:
                raise ValueError("请求内容大小必须在 1 字节到 2 MB 之间。")
            body = json.loads(self.rfile.read(length))
            if route == "/api/import":
                imported = import_plays(body.get("plays", []))
                self._json_response(200, {"imported": len(imported), "plays": imported})
            else:
                play = save_play(body["play"])
                self._json_response(201, {"play": play})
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


def main() -> None:
    parser = argparse.ArgumentParser(
        description=__doc__,
        usage="用法：%(prog)s [--host 地址] [--port 端口]",
        add_help=False,
    )
    parser._optionals.title = "选项"
    parser.add_argument("-h", "--help", action="help", help="显示此帮助信息并退出")
    parser.add_argument("--host", metavar="地址", default="127.0.0.1", help="监听地址（默认仅本机可访问）")
    parser.add_argument("--port", metavar="端口", type=int, default=8766, help="HTTP 端口（默认：8766）")
    args = parser.parse_args()

    server = ThreadingHTTPServer((args.host, args.port), partial(RecordsHandler))
    print(f"ManiaForge 个人记录页已启动：http://{args.host}:{server.server_port}/")
    print("按 Ctrl+C 停止服务。")
    try:
        server.serve_forever()
    except KeyboardInterrupt:
        pass
    finally:
        server.server_close()


if __name__ == "__main__":
    main()
