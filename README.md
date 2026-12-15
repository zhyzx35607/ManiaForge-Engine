# ManiaForge Engine

ManiaForge Engine 是一套面向 osu!mania 的本地谱面工具。Rust 工作区负责谱面解析、验证、转换、难度分析和命令行操作；Python 标准库工具提供浏览器播放器、本地曲库、MIDI 制谱、成绩历史和练习辅助功能。默认数据只保存在本机。

## 功能亮点

- **谱面处理**：检查、规范化、比较和转换 osu!mania、StepMania dance-single 与 ManiaForge JSON 谱面。
- **难度与成绩分析**：计算谱面特征、难度、rating 和 pp；查看逐键判定、个人记录与成绩趋势。
- **本地游玩**：四键播放器支持长按、速度调整、A/B 小节循环、输入偏移、键位布局和结算后重玩。
- **曲库与歌单**：扫描本地谱面和 `AudioFilename` 指向的音频，支持搜索、筛选、收藏、歌单、试听和 LRC 歌词。
- **MIDI 制谱**：从 MIDI 轨道生成不同密度的四键 osu!mania 谱面和 WAV 试听音频。
- **本地优先**：服务默认只监听本机；示例素材为原创或明确许可内容，请只导入自己有权使用的文件。

## 环境要求

基础功能只需要：

- Python 3；
- 稳定版 Rust 和 Cargo（仅构建 `maniaforge` 时需要）。

Node.js 用于部分 JavaScript 检查；真实浏览器冒烟还需要 Python Playwright 和 Chromium。项目不需要安装 JavaScript 前端框架或打包工具。

## 首次构建

所有命令都应从仓库根目录执行。先确认工具链可用：

```sh
python3 --version
cargo --version
```

构建 Rust CLI：

```sh
cargo build --release -p mania-cli
./target/release/maniaforge --help
./target/release/maniaforge score --synthetic --json
```

Cargo 包名是 `mania-cli`，构建出的二进制名是 `maniaforge`。`score --synthetic --json` 使用内置样例验证真实 CLI，无需准备外部谱面。只想快速查看帮助，也可以不构建 release 二进制：

```sh
cargo run -p mania-cli -- --help
```

## 启动本地工具

### 播放器

```sh
python3 tools/ghost_race/serve.py
```

打开 <http://127.0.0.1:8765/>。默认键位是 `S`、`D`、`K`、`L`；播放器会载入仓库内的原创练习素材，也可以导入本地 `.osu` 谱面。

播放器支持速度练习、A/B 区间循环、长按判定、输入偏移校准、按键布局、LRC 歌词、逐键分析和成绩结算。详细说明见[播放器文档](tools/ghost_race/README.md)和[区间练习文档](tools/section_practice/README.md)。

### 曲库

在另一个终端运行：

```sh
python3 tools/song_library/serve.py
```

打开 <http://127.0.0.1:8768/>，添加包含谱面和音频的本地目录并重新扫描。首次启动且尚未建立曲库配置时，会自动索引 `tools/song_library/fixtures` 中的原创示例。曲库默认把启动按钮指向 `http://127.0.0.1:8765/`；播放器使用其他端口时显式传入地址：

```sh
python3 tools/song_library/serve.py --player-url http://127.0.0.1:9000/
```

曲库会读取 `.osu`、`.sm` 和 ManiaForge `.json` 谱面；谱面中的 `AudioFilename` 必须指向实际存在的音频文件。更多搜索、收藏和歌单步骤见[曲库文档](tools/song_library/README.md)。

### 成绩历史

如需在游玩后查看成绩趋势，先启动成绩历史服务：

```sh
python3 -m tools.score_history.cli serve
```

打开 <http://127.0.0.1:8769/>。成绩默认保存在本机；可用 `MANIAFORGE_SCORE_HISTORY_FILE` 或 `MANIAFORGE_RECORDS_FILE` 指定记录文件。命令行帮助和筛选示例：

```sh
python3 -m tools.score_history.cli --help
python3 -m tools.score_history.cli list --song "窗沿的晨光" --difficulty "Normal" --json
```

### 个人记录

个人记录页会显示按谱面分组的本地成绩与速度、准确率变化。启动方式如下：

```sh
python3 tools/personal_records/serve.py
```

打开 <http://127.0.0.1:8766/>。成绩默认保存在本机；可通过 `MANIAFORGE_RECORDS_FILE` 指定记录文件。详细说明见[个人记录文档](tools/personal_records/README.md)。

### 歌单编排器

歌单编排器可整理本地谱面并保存练习歌单和练习记录：

```sh
python3 tools/setlist_builder/serve.py
```

打开 <http://127.0.0.1:8767/>。默认数据保存在 `tools/setlist_builder/setlists/`，可以用 `--data-dir PATH` 指定其他目录。歌单只记录谱面路径，不会复制或移动谱面及音频。

### 谱面编辑器

通常从播放器载入谱面后选择“Edit this chart”，编辑器会在播放器的 `/editor/` 页面打开。也可以独立启动：

```sh
python3 tools/chart_editor/serve.py
```

打开 <http://127.0.0.1:8767/>。独立编辑器的“Open in Player”需要播放器运行在默认端口 `8765`。更多编辑方式见[谱面编辑器文档](tools/chart_editor/README.md)。

### 独立练习查看器

练习查看器可配合本地谱面和音频进行变速、音频偏移和 A/B 区间循环练习：

```sh
python3 -m tools.practice_viewer \
  --chart tools/practice_viewer/fixtures/looping-daydream.osu \
  --audio tools/practice_viewer/fixtures/looping-daydream.wav
```

打开终端显示的本机地址，默认端口为 `8768`。可通过 `--port` 更换端口。该查看器与曲库共用默认端口，不能同时使用默认端口启动两者。

### 输入校准

输入校准器复用播放器端口，默认也是 `8765`，因此不能和播放器同时监听同一个端口。通常直接从播放器的“游戏设置”打开校准页；需要单独启动时先停止播放器：

```sh
python3 tools/input_calibration/serve.py
```

也可以改用其他端口：

```sh
python3 tools/input_calibration/serve.py --port 8775
```

旧兼容命令 `python3 tools/timing_calibration/serve.py` 也会启动当前输入校准器。

## 一键启动曲库和播放器

在仓库根目录执行。浏览器打开曲库地址 <http://127.0.0.1:8768/>，曲库中的“开始游玩”会跳转到 <http://127.0.0.1:8765/>。按 `Ctrl+C` 时，退出钩子会同时停止后台播放器：

```sh
python3 tools/ghost_race/serve.py &
PLAYER_PID=$!
trap 'kill "$PLAYER_PID" 2>/dev/null || true' EXIT
python3 tools/song_library/serve.py
```

如果只需要播放器或曲库，也可以分别启动对应服务。不要在同一个终端重复启动同一端口的服务。

## CLI 示例

CLI 的完整命令包括 `inspect`、`sr`、`pp`、`difficulty`、`rating`、`score`、`batch-scan`、`audio`、`bench`、`generate`、`convert` 和 `arrange`。先查看参数：

```sh
cargo run -p mania-cli -- --help
cargo run -p mania-cli -- inspect --help
```

使用仓库内的练习谱面进行检查和难度分析，也可以替换为自己的谱面路径：

```sh
cargo run --release -p mania-cli -- inspect tools/section_practice/fixtures/loop-study.osu
cargo run --release -p mania-cli -- difficulty tools/section_practice/fixtures/loop-study.osu
cargo run --release -p mania-cli -- rating tools/section_practice/fixtures/loop-study.osu
```

生成 release 二进制后，也可以直接使用：

```sh
./target/release/maniaforge inspect tools/section_practice/fixtures/loop-study.osu
```

具体参数以当前 CLI 帮助为准；不同分析命令对输入格式和输出选项的要求可能不同。

### 曲库 CLI

曲库网页适合交互式搜索和启动游玩；也可以用 CLI 添加目录并扫描谱面：

```sh
python3 -m tools.song_library.cli scan \
  tools/song_library/fixtures/paper-satellites \
  --store /tmp/paper-satellites-library.json
python3 -m tools.song_library.cli scan \
  --rescan \
  --store /tmp/paper-satellites-library.json \
  --json
```

首次命令会保存目录并扫描全部已保存目录；后续使用 `--rescan` 只重新扫描已保存目录。`--store PATH` 指定曲库设置文件，`--json` 输出谱面记录。

## 从 MIDI 生成四键谱面

MIDI 制谱器不依赖额外 Python 套件或商业音源。先查看轨道（编号从 1 开始），再选择旋律轨、密度和长音阈值：

```sh
export TMPDIR="${TMPDIR:-$(mktemp -d)}"
python3 -m tools.midi_chart_maker.cli inspect tools/midi_chart_maker/examples/original-melody.mid
python3 -m tools.midi_chart_maker.cli generate \
  tools/midi_chart_maker/examples/original-melody.mid \
  --track 2 \
  --difficulty easy \
  --hold-threshold-ms 250 \
  --output-dir "$TMPDIR/maniaforge-midi-demo" \
  --title "原创旋律示例" \
  --artist "ManiaForge"
```

将生成的 `.osu` 与 `.wav` 放入已登记的曲库目录并重新扫描，即可从曲库启动。也可以从曲库页面顶部进入“本地 MIDI 制谱”。示例 MIDI 和许可说明见 `tools/midi_chart_maker/examples/`。

## 测试与 CI 检查

### CLI 恢复冒烟

恢复冒烟需要 Bash、Git、稳定版 Rust/Cargo 和 Python 3。在仓库根目录的 Bash 终端运行以下命令，将构建输出和最终摘要保存到仓库外的临时目录；已有的 `TMPDIR` 应指向仓库外可写目录：

```bash
export TMPDIR="${TMPDIR:-$(mktemp -d)}"
set -o pipefail
bash scripts/smoke_ci_play_recovery.sh 2>&1 | tee "$TMPDIR/maniaforge-ci-play-recovery.log"
```

脚本无需参数，使用 `CARGO_TARGET_DIR`（未设置时为仓库的 `target`）构建 release 版 `maniaforge`，复用已有构建缓存并保留构建产物。它将 `crates/mania-chart-converter/fixtures/synthetic.osu` 复制到临时目录，运行 `--help`、样例谱面的 `inspect` 和 `rating --accuracy 0.97`，以及两次 `score --synthetic --json`，并检查结果字段和输出确定性。退出时只清理临时夹具与输出，不清理构建目录；`tee` 保存的日志仍保留在 `$TMPDIR/maniaforge-ci-play-recovery.log`。`pipefail` 确保脚本失败时不会被 `tee` 的成功退出掩盖。

无论成功或失败，脚本都会输出 `head_sha`、`build_status`、`cli_run_status`、`validation_status` 和 `exit_status`。`head_sha` 是本地检出的提交 SHA，不包含未提交修改。状态字段只覆盖上述 CLI 检查，不表示已复现或修复浏览器 CI 故障；这个冒烟不启动浏览器，也不代表完整 CI 已通过。

### 基础检查

先运行最接近改动范围的检查；完整基础检查与 GitHub Actions 一致：

```sh
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
cargo fmt --check
python3 -m unittest tools.song_library.test_index tools.song_library.test_serve tools.setlist_builder.test_setlist_store tools.playlists.test_playlists tools.input_calibration.test_settings tools.personal_records.test_store tools.score_history.test_store
python3 -m unittest tools.lrc_lyrics.test_lrc
python3 tools/midi_chart_maker/smoke.py
node tools/input_calibration/flow_smoke.test.cjs
node tools/ghost_race/tests/smoke.test.cjs
node tools/practice_speed/clock.test.cjs
node tools/personal_records/tests/grouping.test.cjs
node tools/judgement_analysis/analysis.test.cjs
node tools/ghost_race/tests/judgement-ledger.test.cjs
node tools/input_calibration/smoke.test.cjs
```

### 真实浏览器检查

真实浏览器冒烟需要 Python Playwright 和 Chromium。下面的命令在仓库外的 `TMPDIR` 中创建独立虚拟环境，并优先复用已有的 `PLAYWRIGHT_BROWSERS_PATH`；未设置浏览器目录时才使用临时目录。不需要在仓库内创建 venv；已有的 `TMPDIR` 应指向仓库外可写目录：

```sh
export TMPDIR="${TMPDIR:-$(mktemp -d)}"
python3 -m venv "$TMPDIR/venv"
"$TMPDIR/venv/bin/python" -m pip install playwright
export PLAYWRIGHT_BROWSERS_PATH="${PLAYWRIGHT_BROWSERS_PATH:-$TMPDIR/venv/browsers}"
```

如果该浏览器目录已经安装当前 Playwright 版本所需的 Chromium，跳过安装，直接运行冒烟。只有缺少对应浏览器时才执行以下命令；Linux 上 `--with-deps` 还会安装 Chromium 所需的系统依赖：

```sh
"$TMPDIR/venv/bin/python" -m playwright install --with-deps chromium
```

准备好浏览器后，在同一终端从仓库根目录运行与 CI 相同的浏览器冒烟脚本：

```sh
"$TMPDIR/venv/bin/python" tools/section_practice/smoke.py
"$TMPDIR/venv/bin/python" tools/keybinding_editor/smoke.py
"$TMPDIR/venv/bin/python" tools/judgement_analysis/smoke.py
"$TMPDIR/venv/bin/python" tools/song_library/smoke.py
"$TMPDIR/venv/bin/python" tools/result_replay/smoke.py
"$TMPDIR/venv/bin/python" tools/score_history/smoke.py
```

CI 工作流会在 Ubuntu 上使用 `python -m venv`、`playwright install --with-deps chromium` 和同一浏览器路径运行完整冒烟，详见 [`.github/workflows/ci.yml`](.github/workflows/ci.yml)。

远端 CI 必须按本次 `head_sha` 核对对应运行和各项检查结果。缺少对应提交的工作流运行或检查结果时，只能记为尚未验证，不能视为成功；本地冒烟也不能替代远端 CI 结果。

## 失败排查

### `Address already in use`

8765 是播放器和输入校准的默认端口，8767 是歌单编排器和独立谱面编辑器的默认端口，8768 是曲库和独立练习查看器的默认端口。个人记录使用 8766，成绩历史使用 8769。遇到冲突时停止占用端口的旧服务，或为支持 `--port` 的服务指定其他端口：

```sh
python3 tools/ghost_race/serve.py --port 9000
python3 tools/song_library/serve.py --player-url http://127.0.0.1:9000/
```

Linux/macOS 可用 `lsof -iTCP:8765 -sTCP:LISTEN` 查找占用端口的进程；结束服务后通常只需按 `Ctrl+C`，不要强制删除数据文件。

### `ModuleNotFoundError` 或找不到相对路径

请先切换到仓库根目录，再使用 `python3` 运行入口。不要从 `tools/` 子目录直接启动需要仓库根路径的命令：

```sh
cd /path/to/ManiaForge
python3 tools/ghost_race/serve.py
```

### 找不到 Rust、Cargo 或 `maniaforge`

安装稳定版 Rust 并确认 `cargo --version` 正常，然后从仓库根目录运行 `cargo build --release -p mania-cli`。注意 `mania-cli` 是 Cargo 包名，最终文件名是 `maniaforge`，不是 `mania-cli`。

### 浏览器冒烟提示 Playwright 或 Chromium 缺失

先按“真实浏览器检查”创建虚拟环境并安装 Python Playwright，确认继续使用已有的 `PLAYWRIGHT_BROWSERS_PATH`，不要把可用的浏览器缓存切换到空目录。已有兼容 Chromium 时无需重复下载；仅在提示缺少对应浏览器时，在同一终端用相同的解释器和目录安装。Linux CI 环境还需要系统依赖，因此使用：

```sh
export PLAYWRIGHT_BROWSERS_PATH="${PLAYWRIGHT_BROWSERS_PATH:-$TMPDIR/venv/browsers}"
"$TMPDIR/venv/bin/python" -m playwright install --with-deps chromium
```

### CLI 恢复冒烟失败或与 CI 结果不一致

先保留 `$TMPDIR/maniaforge-ci-play-recovery.log`，核对其中的 `head_sha` 与 GitHub Actions 运行的提交，并检查本地是否有未提交修改。`build_status=FAIL` 时从 Cargo 构建错误排查；`cli_run_status=FAIL` 表示样例夹具准备或真实 CLI 命令执行失败；`validation_status=FAIL` 表示重复输出比较或帮助、谱面、评级、成绩 JSON 校验失败。`NOT_RUN` 表示该阶段尚未开始，应先排查前面的错误。根据日志中最先出现的错误修复后重新运行，不能仅凭 CLI 冒烟成功判断浏览器检查或整套 CI 已通过。

### 曲库为空、歌曲无法启动或没有音频

在曲库页面重新扫描已登记目录，确认谱面路径存在，且 `.osu` 的 `AudioFilename` 是相对于该谱面目录的有效文件名。曲库不会复制或下载音频，也不会用其他歌曲静默替换缺失资源。启动按钮无法跳转时，确认播放器已经运行，并检查曲库的 `--player-url` 是否与播放器的实际端口一致。

### 成绩历史没有新记录

先启动 `python3 -m tools.score_history.cli serve`，再从曲库或播放器完成一局。若使用了临时环境变量，确认 `MANIAFORGE_SCORE_HISTORY_FILE`、`MANIAFORGE_RECORDS_FILE` 和播放器进程使用的是同一文件；刷新历史页面即可读取新结算。

## 工作区导航

- `crates/mania-cli`：Rust 命令行入口，输出 `maniaforge`。
- `crates/mania-parser`、`crates/mania-validation`：谱面解析与验证。
- `crates/mania-chart-converter`：osu!mania、StepMania 与 JSON 转换。
- `crates/mania-difficulty`、`crates/mania-difficulty-rating`、`crates/mania-pp`：特征、难度、rating 与表现分析。
- `tools/ghost_race`、`tools/section_practice`：浏览器播放器与小节循环练习。
- `tools/song_library`、`tools/playlists`：曲库、收藏和歌单；详细步骤见[曲库文档](tools/song_library/README.md)。
- `tools/score_history`、`tools/personal_records`：成绩历史与个人记录。
- `tools/midi_chart_maker`：MIDI 轨道读取、四键制谱、WAV 生成与冒烟检查。
- `tools/chart_editor`、`tools/difficulty_arranger`、`tools/difficulty_lab`：谱面编辑和难度编排分析。
- `tools/input_calibration`、`tools/keybinding_editor`、`tools/lrc_lyrics`：输入偏移、键位布局和同步歌词。
- `tools/judgement_analysis`、`tools/result_replay`：逐键判定与结算重玩验证。

各工具目录中的 README 提供专项操作说明；所有成绩、歌单和玩家设置默认只保存在本机。
