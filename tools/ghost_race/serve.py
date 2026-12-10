#!/usr/bin/env python3
"""启动本地练习播放器，保存练习成绩，并按音频时间显示歌库 LRC 的当前句与下一句。"""

from __future__ import annotations

import argparse
import json
import math
import re
import sys
from functools import partial
from http.server import SimpleHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path
from urllib.parse import parse_qs, urlsplit


TOOL_DIR = Path(__file__).resolve().parent
REPO_ROOT = TOOL_DIR.parents[1]
sys.path.insert(0, str(REPO_ROOT))

from tools.score_history.serve import save_play  # noqa: E402
from tools.score_history.store import query_records  # noqa: E402
from tools.input_calibration.settings import read_preferences, validate_keybindings, write_preferences  # noqa: E402
from tools.lrc_lyrics.parser import parse_lrc  # noqa: E402
from tools.lrc_lyrics.store import LyricsStore  # noqa: E402


class GhostRaceHandler(SimpleHTTPRequestHandler):
    def __init__(self, *args, lyrics_store: LyricsStore | None = None, **kwargs):
        self.lyrics_store = lyrics_store or LyricsStore()
        super().__init__(*args, **kwargs)

    def translate_path(self, path: str) -> str:
        request_path = urlsplit(path).path
        if request_path in {"/score-history", "/score-history/", "/score-history/index.html"}:
            return str(REPO_ROOT / "tools" / "score_history" / "index.html")
        if request_path.startswith("/score-history/"):
            asset = request_path.removeprefix("/score-history/")
            if asset in {"app.js", "styles.css"}:
                return str(REPO_ROOT / "tools" / "score_history" / asset)
            return str(REPO_ROOT / "tools" / "score_history" / "index.html")
        if request_path in {"/keybinding-editor", "/keybinding-editor/", "/keybinding-editor/index.html"}:
            return str(REPO_ROOT / "tools" / "keybinding_editor" / "index.html")
        if request_path.startswith("/keybinding-editor/"):
            asset = request_path.removeprefix("/keybinding-editor/")
            if asset in {"app.js", "styles.css"}:
                return str(REPO_ROOT / "tools" / "keybinding_editor" / asset)
            return str(REPO_ROOT / "tools" / "keybinding_editor" / "index.html")
        if request_path in {"/input-calibration", "/input-calibration/", "/input-calibration/index.html"}:
            return str(REPO_ROOT / "tools" / "input_calibration" / "index.html")
        if request_path in {"/judgement-analysis", "/judgement-analysis/", "/judgement-analysis/index.html"}:
            return str(REPO_ROOT / "tools" / "judgement_analysis" / "index.html")
        if request_path.startswith("/judgement-analysis/"):
            asset = request_path.removeprefix("/judgement-analysis/")
            if asset in {"app.js", "stats.js", "styles.css"}:
                return str(REPO_ROOT / "tools" / "judgement_analysis" / asset)
            return str(REPO_ROOT / "tools" / "judgement_analysis" / "index.html")
        if request_path == "/hit-timing-review/aggregation.js":
            return str(REPO_ROOT / "tools" / "hit_timing_review" / "aggregation.js")
        if request_path == "/sample/evening-garden.osu":
            return str(REPO_ROOT / "tools" / "personal_records" / "fixtures" / "evening-garden.osu")
        if request_path in {"/lrc-demo/skyline-demo.osu", "/lrc-demo/skyline-demo.wav"}:
            asset = request_path.removeprefix("/lrc-demo/")
            return str(REPO_ROOT / "tools" / "lrc_lyrics" / "fixtures" / asset)
        if request_path == "/section-practice/state.js":
            return str(REPO_ROOT / "tools" / "section_practice" / "state.js")
        if request_path == "/practice-speed/clock.js":
            return str(REPO_ROOT / "tools" / "practice_speed" / "clock.js")
        if request_path == "/judgement-ledger.js":
            return str(REPO_ROOT / "tools" / "ghost_race" / "judgement-ledger.js")
        section_sample = {
            "/section-practice/fixtures/loop-study.osu": "loop-study.osu",
            "/section-practice/fixtures/loop-study.wav": "loop-study.wav",
        }
        if request_path in section_sample:
            return str(REPO_ROOT / "tools" / "section_practice" / "fixtures" / section_sample[request_path])
        if request_path in ("/editor", "/editor/"):
            return str(REPO_ROOT / "tools" / "chart_editor" / "index.html")
        if request_path.startswith("/editor/"):
            asset = request_path.removeprefix("/editor/")
            if asset in {"index.html", "styles.css", "app.js", "model.js"}:
                return str(REPO_ROOT / "tools" / "chart_editor" / asset)
        return super().translate_path(path)

    def _json(self, status: int, value: dict) -> None:
        encoded = json.dumps(value, ensure_ascii=False).encode("utf-8")
        self.send_response(status)
        self.send_header("Content-Type", "application/json; charset=utf-8")
        self.send_header("Cache-Control", "no-store")
        self.send_header("Content-Length", str(len(encoded)))
        self.end_headers()
        self.wfile.write(encoded)

    def do_GET(self) -> None:
        request_path = urlsplit(self.path).path
        history_path = request_path.removeprefix("/score-history") if request_path.startswith("/score-history/api/") else request_path
        if history_path in {"/api/history", "/api/summary", "/api/records"}:
            try:
                query = parse_qs(urlsplit(self.path).query, keep_blank_values=True)
                result = query_records(
                    song=_single_query(query, "song"),
                    song_id=_single_query(query, "song_id"),
                    chart_id=_single_query(query, "chart_id"),
                    difficulty=_single_query(query, "difficulty"),
                    date_from=_single_query(query, "from"),
                    date_to=_single_query(query, "to"),
                )
                if history_path == "/api/history":
                    payload = {"records": result["records"]}
                elif history_path == "/api/summary":
                    payload = {key: result[key] for key in ("best", "recent", "trend")}
                else:
                    payload = result
                self._json(200, payload)
            except (OSError, ValueError) as error:
                self._json(400, {"error": str(error)})
            return
        if request_path == "/api/lyrics":
            try:
                query = parse_qs(urlsplit(self.path).query, keep_blank_values=True)
                song_ids = query.get("song_id", [])
                if len(song_ids) != 1 or not song_ids[0].strip():
                    raise ValueError("必须提供唯一的 song_id")
                record = self.lyrics_store.get(song_ids[0])
                lines = parse_lrc(record["lrc_text"]) if record else []
                self._json(200, {"lyrics": record, "lines": lines})
            except (OSError, ValueError) as error:
                self._json(400, {"error": str(error)})
            return
        if request_path == "/api/settings":
            try:
                self._json(200, read_preferences())
            except (OSError, ValueError, RuntimeError) as error:
                self._json(500, {"error": f"读取本机输入设置失败：{error}"})
            return
        if request_path in {"/section-practice/fixtures/loop-study.wav", "/lrc-demo/skyline-demo.wav"}:
            self._serve_audio_range()
            return
        super().do_GET()

    def _serve_audio_range(self) -> None:
        path = Path(self.translate_path(self.path))
        try:
            size = path.stat().st_size
        except OSError:
            self.send_error(404)
            return
        requested = self.headers.get("Range")
        if not requested:
            self.send_response(200)
            self.send_header("Content-Type", self.guess_type(str(path)))
            self.send_header("Accept-Ranges", "bytes")
            self.send_header("Content-Length", str(size))
            self.end_headers()
            with path.open("rb") as audio:
                self.copyfile(audio, self.wfile)
            return
        match = re.fullmatch(r"bytes=(\d*)-(\d*)", requested.strip())
        if not match or not size:
            self.send_response(416)
            self.send_header("Content-Range", f"bytes */{size}")
            self.send_header("Content-Length", "0")
            self.end_headers()
            return
        first, last = match.groups()
        if not first:
            suffix_length = int(last or "0")
            start = max(0, size - suffix_length)
            end = size - 1
        else:
            start = int(first)
            end = min(int(last) if last else size - 1, size - 1)
        if start >= size or end < start:
            self.send_response(416)
            self.send_header("Content-Range", f"bytes */{size}")
            self.send_header("Content-Length", "0")
            self.end_headers()
            return

        length = end - start + 1
        self.send_response(206)
        self.send_header("Content-Type", self.guess_type(str(path)))
        self.send_header("Accept-Ranges", "bytes")
        self.send_header("Content-Range", f"bytes {start}-{end}/{size}")
        self.send_header("Content-Length", str(length))
        self.end_headers()
        with path.open("rb") as audio:
            audio.seek(start)
            remaining = length
            while remaining:
                chunk = audio.read(min(64 * 1024, remaining))
                if not chunk:
                    break
                self.wfile.write(chunk)
                remaining -= len(chunk)

    def do_POST(self) -> None:
        request_path = urlsplit(self.path).path
        if request_path.startswith("/score-history/api/"):
            request_path = request_path.removeprefix("/score-history")
        if request_path == "/api/lyrics":
            try:
                length = int(self.headers.get("Content-Length", "0"))
                request = json.loads(self.rfile.read(length)) if length else {}
                if not isinstance(request, dict):
                    raise ValueError("歌词设置请求必须是 JSON 对象")
                song_id = request.get("song_id")
                offset_ms = request.get("offset_ms")
                lyrics = self.lyrics_store.set_offset(song_id, offset_ms)
            except json.JSONDecodeError:
                self._json(400, {"error": "歌词设置请求格式无效"})
                return
            except KeyError:
                self._json(404, {"error": "这首歌尚未导入歌词"})
                return
            except (OSError, TypeError, ValueError) as error:
                self._json(400, {"error": str(error)})
                return
            self._json(200, {"lyrics": lyrics})
            return
        if request_path == "/api/results":
            try:
                length = int(self.headers.get("Content-Length", "0"))
                body = json.loads(self.rfile.read(length))
                play = body.get("play", body) if isinstance(body, dict) else body
                saved = save_play(play)
            except (ValueError, TypeError, json.JSONDecodeError) as error:
                self._json(400, {"error": str(error)})
                return
            self._json(201, {"play": saved})
            return
        if request_path not in {"/api/save", "/api/reset", "/api/restore"}:
            self.send_error(404)
            return
        try:
            length = int(self.headers.get("Content-Length", "0"))
            request = json.loads(self.rfile.read(length)) if length else {}
            preferences = read_preferences()
            if request_path == "/api/save":
                if not isinstance(request, dict) or not request:
                    raise ValueError("设置请求必须包含输入偏移或按键布局")
                if "timing_offset_ms" in request:
                    value = request["timing_offset_ms"]
                    if isinstance(value, bool) or not isinstance(value, (int, float)) or not math.isfinite(value):
                        raise ValueError("输入偏移必须是有限毫秒数")
                    if not -200 <= value <= 200:
                        raise ValueError("输入偏移须在 −200 至 +200 毫秒之间")
                    preferences["previous_timing_offset_ms"] = preferences["timing_offset_ms"]
                    preferences["timing_offset_ms"] = float(value)
                if "keybindings" in request:
                    preferences["keybindings"] = validate_keybindings(request["keybindings"])
                if not {"timing_offset_ms", "keybindings"}.intersection(request):
                    raise ValueError("设置请求必须包含输入偏移或按键布局")
            elif request_path == "/api/reset":
                preferences["previous_timing_offset_ms"] = preferences["timing_offset_ms"]
                preferences["timing_offset_ms"] = 0.0
            else:
                preferences["timing_offset_ms"] = preferences["previous_timing_offset_ms"]
            write_preferences(preferences)
        except json.JSONDecodeError:
            self._json(400, {"error": "设置请求格式无效"})
            return
        except (OSError, RuntimeError) as error:
            self._json(400, {"error": f"无法保存本机设置：{error}"})
            return
        except (ValueError, TypeError) as error:
            self._json(400, {"error": str(error)})
            return
        self._json(200, preferences)


class ChineseArgumentParser(argparse.ArgumentParser):
    def format_usage(self) -> str:
        return super().format_usage().replace("usage: ", "用法：", 1)

    def format_help(self) -> str:
        return super().format_help().replace("usage: ", "用法：", 1)


def main() -> None:
    parser = ChineseArgumentParser(
        description=__doc__,
        usage="%(prog)s [--host 地址] [--port 端口]",
        add_help=False,
    )
    parser._optionals.title = "选项"
    parser.add_argument("-h", "--help", action="help", help="显示此帮助信息并退出")
    parser.add_argument("--host", metavar="地址", default="127.0.0.1", help="监听地址（默认仅本机可访问）")
    parser.add_argument("--port", metavar="端口", type=int, default=8765, help="HTTP 端口（默认 8765）")
    args = parser.parse_args()

    handler = partial(GhostRaceHandler, directory=str(TOOL_DIR))
    server = ThreadingHTTPServer((args.host, args.port), handler)
    print(f"练习播放器已启动：http://{args.host}:{server.server_port}/")
    print("按 Ctrl+C 停止服务。")
    try:
        server.serve_forever()
    except KeyboardInterrupt:
        pass
    finally:
        server.server_close()


def _single_query(query: dict[str, list[str]], key: str) -> str | None:
    values = query.get(key, [])
    if len(values) > 1:
        raise ValueError(f"{key} 筛选条件只能出现一次")
    return values[0] or None if values else None


if __name__ == "__main__":
    main()
