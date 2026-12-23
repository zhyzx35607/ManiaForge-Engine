# ManiaForge Engine

ManiaForge Engine 是一套面向 osu!mania 的开源谱面工具链。Rust 工作区提供谱面解析、验证、转换、难度分析、音频分析和谱面生成等能力，Python 工具提供本地曲库、浏览器练习播放器和成绩记录页面。所有服务默认只监听本机地址，谱面、音频和练习记录都可以留在本机。

## 功能亮点

- **谱面处理与分析**：解析、验证、规范化和批量扫描 osu!mania 谱面，支持 osu!mania、StepMania `.sm` 与 ManiaForge 规范 JSON 的转换。
- **难度与表现分析**：计算星级难度、表现值、评级和谱面特征，支持难度解释、谱面比较、难度编排和音频分析。
- **谱面生成**：从节拍网格生成谱面，也可以从 MIDI 轨道生成四键谱面和试听 WAV。`tools/midi_chart_maker` 提供命令行和曲库页面入口。
- **Ghost Race 练习播放器**：导入 `.osu` 谱面，圈选 A/B 片段，使用 0.50×、0.75×、0.90× 或 1.00× 速度循环练习，支持长按判定、输入偏移校准、按键布局编辑和逐键判定分析。
- **本地曲库与歌单**：扫描 `.osu`、`.sm` 和规范 JSON，按歌曲归组，搜索曲名、艺术家、谱师和难度，按 OD、键数或收藏筛选，管理收藏和歌单，并从曲库直接启动播放器。
- **辅助工具**：包含谱面编辑器、难度实验室、练习歌单编排器、个人记录、成绩历史、LRC 歌词导入和按键布局编辑等工具。

## 安装

- 使用浏览器工具需要 Python 3。它们使用 Python 标准库提供服务，不需要安装 JavaScript 或前端构建依赖。
- 使用 Rust 命令行工具需要稳定版 Rust 和 Cargo。
- Playwright 与 Chromium 只用于浏览器冒烟测试，不是日常运行的前置依赖。若机器已有 Chromium 缓存，请直接复用并设置 `PLAYWRIGHT_BROWSERS_PATH`，不要重复下载；只有全新环境才需要安装：

  ```sh
  python3 -m pip install playwright
  python3 -m playwright install chromium
  ```

## 一键启动曲库和播放器

在仓库根目录执行以下命令。曲库位于 <http://127.0.0.1:8768/>，播放器位于 <http://127.0.0.1:8765/>。按 `Ctrl+C` 停止曲库时，脚本也会关闭播放器。

```sh
python3 tools/ghost_race/serve.py &
PLAYER_PID=$!
trap 'kill "$PLAYER_PID" 2>/dev/null || true' EXIT
python3 tools/song_library/serve.py
```

曲库首次启动且尚未存在配置文件时，会索引仓库附带的示例曲目。使用“曲库目录”添加自己的谱面目录，重新扫描后选择歌曲和具体难度即可进入 Ghost Race。也可以只启动其中一个服务：

```sh
python3 tools/ghost_race/serve.py       # http://127.0.0.1:8765/
python3 tools/song_library/serve.py     # http://127.0.0.1:8768/
```

## 快速开始

### 使用 Rust 命令行

构建 `maniaforge` 后，可以直接分析本地谱面：

```sh
cargo build --release -p mania-cli
./target/release/maniaforge --help
./target/release/maniaforge inspect path/to/chart.osu
./target/release/maniaforge difficulty path/to/chart.osu --json
```

常用命令包括：

| 命令 | 用途 |
| --- | --- |
| `inspect` | 查看谱面摘要 |
| `sr`、`pp`、`rating` | 计算星级难度、表现值和表现评级 |
| `difficulty FILE.osu` | 分析谱面难度 |
| `difficulty explain FILE.osu` | 查看难度组成 |
| `difficulty compare FIRST.osu SECOND.osu` | 比较两张谱面 |
| `difficulty --synthetic NAME` | 分析内置示例谱面，`NAME` 可用 `alternating`、`jacks` 或 `chords` |
| `score --synthetic` | 计算内置示例成绩 |
| `batch-scan` | 批量扫描多个 `.osu` 文件 |
| `audio` | 分析 WAV 音频 |
| `bench [OBJECTS]` | 运行解析基准 |
| `generate`、`convert` | 生成或转换谱面 |
| `arrange` | 使用预设调整谱面难度 |

### 使用浏览器工具

1. 打开曲库页面并添加含有谱面和音频的本地目录。
2. 搜索歌曲，选择要游玩的谱面难度，点击启动播放器。
3. 在播放器中设置键位、输入偏移或 A/B 练习片段，然后开始游玩。
4. 结算成绩会保存在本机。需要查看记录时启动成绩历史或个人记录页面。

## 常用工具入口

| 工具 | 启动方式或地址 | 说明 |
| --- | --- | --- |
| Ghost Race | `python3 tools/ghost_race/serve.py`，8765 端口 | osu!mania 练习播放器、片段循环和逐键分析 |
| 本地曲库 | `python3 tools/song_library/serve.py`，8768 端口 | 扫描、搜索、筛选、收藏、歌单和连续游玩 |
| 个人记录 | `python3 tools/personal_records/serve.py`，8766 端口 | 查看按谱面整理的本地练习记录 |
| 练习歌单编排器 | `python3 tools/setlist_builder/serve.py`，8767 端口 | 编排谱面顺序并连续发送到播放器 |
| 成绩历史 | `python3 tools/score_history/serve.py`，8769 端口 | 按歌曲、难度和日期筛选结算成绩 |
| MIDI 制谱 | `python3 -m tools.midi_chart_maker.cli --help` | 检查 MIDI 轨道并生成四键谱面和 WAV |
| 谱面编辑器 | 推荐从 Ghost Race 选择 **Edit this chart** 打开 `/editor/`；独立运行 `python3 tools/chart_editor/serve.py` 后访问 <http://127.0.0.1:8767/> | 在浏览器中编辑本地谱面。独立端口与 Setlist Builder 默认端口相同 |
| 难度实验室 | `python3 tools/difficulty_lab/cli.py CHART.osu --format html --output scorecard.html` | 生成 HTML 难度 scorecard，也支持 `json`、`markdown` 和 `all` |
| 难度编排器 | `cargo run -p mania-cli -- arrange tools/difficulty_arranger/fixtures/phrase-chart.osu --preset gentle --output tools/difficulty_arranger/fixtures/phrase-chart-gentle.osu` | 使用 `gentle` 或 `easy` 预设导出较低难度谱面 |

各工具目录中的 README 提供参数、数据文件位置和更完整的操作说明。

## 开发与检查

```sh
cargo test --workspace
cargo fmt --check
cargo clippy --workspace --all-targets -- -D warnings
```

已有 Chromium 缓存时，可以这样运行仓库中的浏览器冒烟脚本；全新环境先按上面的命令安装：

```sh
export PLAYWRIGHT_BROWSERS_PATH="${PLAYWRIGHT_BROWSERS_PATH:-$HOME/.cache/ms-playwright}"
python3 tools/song_library/smoke.py
```

## 目录导航

- `crates/mania-cli`：Rust 命令行工具，生成的二进制名为 `maniaforge`。
- `crates/mania-parser`、`crates/mania-validation`：谱面解析和验证。
- `crates/mania-chart-converter`、`crates/mania-chart-convert`：谱面格式转换。
- `crates/mania-difficulty*`、`crates/mania-performance*`、`crates/mania-rating`：难度、性能和评级分析。
- `crates/mania-generator`、`crates/mania-chart-generator`、`crates/mania-audio*`：谱面生成和音频处理。
- `tools/ghost_race`、`tools/song_library`：练习播放器和本地曲库。
- `tools/midi_chart_maker`、`tools/chart_editor`、`tools/input_calibration`：制谱、编辑和输入校准。
- `tools/score_history`、`tools/personal_records`、`tools/setlist_builder`：成绩、个人记录和练习歌单。

## 许可与素材

代码采用 MIT 许可，详见根目录的 [LICENSE](LICENSE)。仓库附带的示例谱面、音频、MIDI 和歌词各自的许可说明位于对应工具目录。导入或分享其他谱面、音频和歌词前，请确认自己拥有相应的使用权。
