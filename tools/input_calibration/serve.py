#!/usr/bin/env python3
"""从 ManiaForge 播放器启动输入偏移校准页。"""

import argparse
import sys
from functools import partial
from http.server import ThreadingHTTPServer
from pathlib import Path

REPO_ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(REPO_ROOT))

from tools.ghost_race.serve import GhostRaceHandler, TOOL_DIR  # noqa: E402


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description="启动 ManiaForge 播放器与输入偏移校准页")
    parser.add_argument("--host", default="127.0.0.1", help="监听地址，默认仅本机可访问")
    parser.add_argument("--port", type=int, default=8765, help="HTTP 端口，默认 8765")
    args = parser.parse_args()
    server = ThreadingHTTPServer((args.host, args.port), partial(GhostRaceHandler, directory=str(TOOL_DIR)))
    print(f"ManiaForge 输入偏移校准已就绪：http://{args.host}:{server.server_port}/input-calibration/", flush=True)
    try:
        server.serve_forever()
    except KeyboardInterrupt:
        pass
    finally:
        server.server_close()
