#!/usr/bin/env bash
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
TMPDIR="${TMPDIR:-/tmp}"
PLAYWRIGHT_BROWSERS_PATH="${PLAYWRIGHT_BROWSERS_PATH:-${HOME}/.cache/ms-playwright}"
export TMPDIR PLAYWRIGHT_BROWSERS_PATH

cd "$ROOT"

for command_name in cargo python3; do
    if ! command -v "$command_name" >/dev/null 2>&1; then
        printf '缺少运行依赖：%s\n' "$command_name" >&2
        exit 1
    fi
done

if ! mkdir -p "$TMPDIR"; then
    printf '无法创建临时目录：%s\n' "$TMPDIR" >&2
    exit 1
fi

printf '依赖检查：Rust/Cargo、Python 3、Playwright Python 包与 Chromium；浏览器以无头模式运行，不需要桌面显示服务。\n'
printf 'Python：%s\n' "$(python3 --version 2>&1)"
printf 'Cargo：%s\n' "$(cargo --version)"
printf 'Chromium 搜索目录：%s\n' "$PLAYWRIGHT_BROWSERS_PATH"
python3 - <<'PY'
from pathlib import Path
import sys

if sys.version_info < (3, 9):
    raise SystemExit("需要 Python 3.9 或更新版本")

try:
    from playwright.sync_api import sync_playwright
except ImportError as error:
    raise SystemExit("缺少 Playwright Python 包；请运行 python3 -m pip install playwright") from error

with sync_playwright() as playwright:
    chromium = Path(playwright.chromium.executable_path)
    if not chromium.is_file():
        raise SystemExit(f"缺少兼容 Chromium：{chromium}；首次安装请运行 python3 -m playwright install chromium")
    print(f"Playwright Chromium：{chromium}")
PY

EVIDENCE_DIR="$(mktemp -d "$TMPDIR/maniaforge-rust-play-recovery.XXXXXX")"
printf '证据目录：%s\n' "$EVIDENCE_DIR"

printf '\n[1/3] 构建 Rust 工作区：cargo build --workspace\n'
cargo build --workspace

printf '\n[2/3] 真实浏览器选曲、游玩与结算\n'
python3 tools/result_replay/smoke.py --artifact-dir "$EVIDENCE_DIR" 2>&1 | tee "$EVIDENCE_DIR/smoke.log"

printf '\n[3/3] 核对结算产物\n'
for artifact in player.log library.log settlement.json settlement.png smoke.log; do
    if [[ ! -s "$EVIDENCE_DIR/$artifact" ]]; then
        printf '缺少或为空的冒烟产物：%s\n' "$EVIDENCE_DIR/$artifact" >&2
        exit 1
    fi
done
python3 - "$EVIDENCE_DIR/settlement.json" <<'PY'
import json
import sys
from pathlib import Path

records = json.loads(Path(sys.argv[1]).read_text(encoding="utf-8"))
if len(records) != 2:
    raise SystemExit(f"预期两局结算记录，实际为 {len(records)} 条")
if any(record["chart"]["title"] != "Loop Study" for record in records):
    raise SystemExit("结算记录与实际样例曲目不匹配")
if any(record["chart"]["difficulty"] != "Four Lanes" for record in records):
    raise SystemExit("结算记录与实际样例谱面不匹配")
if any(record["rate"] != 0.9 or record["accuracy"] <= 0 for record in records):
    raise SystemExit("结算记录缺少有效判定或速度不匹配")
print("结算核对通过：Loop Study / Four Lanes，0.90×，两条有效局记录。")
PY
printf '结算截图：%s/settlement.png\n服务日志：%s/player.log、%s/library.log\n' "$EVIDENCE_DIR" "$EVIDENCE_DIR" "$EVIDENCE_DIR"
