#!/usr/bin/env python3
"""Serve the local Mania chart editor."""

from __future__ import annotations

import argparse
from functools import partial
from http.server import SimpleHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path


TOOL_DIR = Path(__file__).resolve().parent


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--host", default="127.0.0.1", help="bind address (default: loopback only)")
    parser.add_argument("--port", type=int, default=8767, help="HTTP port (default: 8767)")
    args = parser.parse_args()

    handler = partial(SimpleHTTPRequestHandler, directory=str(TOOL_DIR))
    server = ThreadingHTTPServer((args.host, args.port), handler)
    print(f"Mania Chart Editor ready at http://{args.host}:{server.server_port}/")
    print("Press Ctrl+C to stop.")
    try:
        server.serve_forever()
    except KeyboardInterrupt:
        pass
    finally:
        server.server_close()


if __name__ == "__main__":
    main()
