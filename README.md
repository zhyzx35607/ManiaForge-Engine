# ManiaForge Engine

ManiaForge Engine 是一套开源的 osu!mania 谱面工具，包含谱面分析、四键制谱、本地曲库和浏览器练习播放器。Rust 工作区提供谱面概览、转换和难度分析等命令；浏览器服务使用 Python 3 标准库，无需安装前端依赖。数据默认保存在本机。

## 功能

- **MIDI 制谱**：选择本机 MIDI 和旋律轨，查看轨道信息、试听旋律并预览四键分布；选择简单或标准密度及长音阈值，生成可由播放器加载的 osu!mania 谱面和 WAV 试听音频。
- **谱面处理**：解析、验证、规范化和比较谱面；支持 osu!mania、StepMania dance-single 与版本化 JSON 之间的转换，并提供难度分析工具。
- **本地游玩和练习**：浏览器播放器支持四键游玩、长按判定、A/B 区间循环、速度调整、输入偏移校准、键位编辑和结算复盘；练习设置不会改写原谱。
- **曲库和歌单**：扫描本机曲目、试听和收藏歌曲，按指定歌曲与难度编排歌单，并导入 LRC 歌词。
- **成绩历史**：在本机保存游玩成绩，可按歌曲、难度与日期筛选并查看趋势。
- **辅助工具**：包括谱面编辑器、输入偏移校准、个人记录、逐键判定分析和难度编排等浏览器工具。
- **本地素材**：示例素材为原创或明确许可内容。请只导入和分享自己有权使用的 MIDI、谱面及音频。

## 安装与启动

浏览器服务需要 Python 3，无需安装前端依赖。Rust 命令行工具以及曲库启动时转换 StepMania `.sm` 或标准 JSON 谱面需要稳定版 Rust 和 Cargo；osu!mania `.osu` 谱面可直接加载。

### 一键启动曲库和播放器

在仓库根目录运行以下命令，打开 <http://127.0.0.1:8768/> 使用曲库；播放器运行在 <http://127.0.0.1:8765/>。结束时按 `Ctrl+C`，脚本会停止另一个服务。

```sh
python3 tools/ghost_race/serve.py &
PLAYER_PID=$!
trap 'kill "$PLAYER_PID" 2>/dev/null || true' EXIT
python3 tools/song_library/serve.py
```

曲库会自动索引仓库自带的原创示例曲；也可添加本机曲目目录。分别启动服务时使用：

```sh
python3 tools/song_library/serve.py
```

```sh
python3 tools/ghost_race/serve.py
```

曲库默认地址为 <http://127.0.0.1:8768/>，播放器为 <http://127.0.0.1:8765/>。启动方式、筛选、歌单、练习和重玩说明见[本地曲库操作说明](tools/song_library/README.md)及[练习播放器说明](tools/ghost_race/README.md)。

可选的成绩历史服务：

```sh
python3 -m tools.score_history.cli serve
```

打开 <http://127.0.0.1:8769/> 查看成绩历史。校准步骤见[输入偏移校准说明](tools/input_calibration/README.md)。

成绩也可通过命令行筛选：

```sh
python3 -m tools.score_history.cli list --song "窗沿的晨光" --difficulty "Normal" --from 2026-01-01 --json
```

省略筛选选项会列出全部成绩；帮助信息可通过 `python3 -m tools.score_history.cli --help` 查看。

## 从 MIDI 生成四键谱面

制谱命令不依赖额外 Python 套件或商业音源。先查看 MIDI 的轨道编号、名称和音符数；轨道编号从 1 开始。然后选择旋律轨、难度和长音阈值：

```sh
python3 -m tools.midi_chart_maker.cli inspect tools/midi_chart_maker/examples/original-melody.mid
python3 -m tools.midi_chart_maker.cli generate tools/midi_chart_maker/examples/original-melody.mid --track 2 --difficulty easy --hold-threshold-ms 250 --output-dir /tmp/maniaforge-midi-demo --title "原创旋律示例" --artist "ManiaForge"
python3 -m tools.midi_chart_maker.cli generate tools/midi_chart_maker/examples/original-melody.mid --track 2 --difficulty hard --hold-threshold-ms 250 --output-dir /tmp/maniaforge-midi-demo --title "原创旋律示例" --artist "ManiaForge"
```

`easy` 和 `hard` 分别生成较低和较高的音符密度；超过阈值的 MIDI 音符会转成长按。每档谱面配有合成 WAV 音频，命令会显示生成结果和四键分布。示例 MIDI 第 2 轨是旋律轨，并包含速度变化；原创素材采用 CC0 许可，见 [示例许可](tools/midi_chart_maker/examples/LICENSE.txt)。

也可以从曲库页面顶部进入“本地 MIDI 制谱”：选择 MIDI 后试听轨道，设置旋律轨、难度和长音阈值，再查看按键分布并生成文件。将生成文件放入已登记的曲库目录并重新扫描，即可从曲库正常加载和游玩。

## 详细文档

更多使用说明与功能细节见[曲库与歌单](tools/song_library/README.md)、[播放器与区间练习](tools/ghost_race/README.md)、[输入偏移校准](tools/input_calibration/README.md)、[逐键判定分析](tools/judgement_analysis/README.md)。

## 构建与检查

构建 Rust 命令行工具：

```sh
cargo build --release -p mania-cli
cargo run -p mania-cli -- --help
```

命令行帮助以简体中文列出谱面检查、难度分析、转换和批量扫描等命令。查看指定谱面概览：

```sh
cargo run -p mania-cli -- inspect FILE.osu
```

运行 Rust 工作区检查：

```sh
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
cargo fmt --check
```

GitHub Actions 还会执行 Python、Node.js 和浏览器交互检查，完整命令见 [CI 工作流](.github/workflows/ci.yml)。

## 工作区导航

- `crates/mania-parser`、`crates/mania-validation`：谱面解析与验证。
- `crates/mania-chart-converter`：osu!mania、StepMania 与版本化 JSON 格式转换。
- `crates/mania-difficulty`、`crates/mania-difficulty-rating`、`crates/mania-pp`：谱面特征、难度估算与表现分析。
- `crates/mania-cli`：Rust 命令行工具，例如 `cargo run -p mania-cli -- inspect FILE.osu`。
- `tools/midi_chart_maker`：本地 MIDI 轨道读取、四键制谱、合成音频与冒烟检查。
- `tools/ghost_race`、`tools/section_practice`：浏览器播放器、区间循环和练习统计。
- `tools/song_library`、`tools/playlists`：本地曲库、收藏和歌单。
- `tools/score_history`：按歌曲、难度和日期查询结算成绩，并展示成绩趋势。
- `tools/chart_editor`、`tools/personal_records`、`tools/judgement_analysis`：谱面编辑、个人记录和逐键判定分析。
- `tools/lrc_lyrics`、`tools/input_calibration`：同步歌词和输入偏移校准。
- `tools/keybinding_editor`：编辑、试听和保存各轨道按键布局。
- `tools/difficulty_arranger`、`tools/difficulty_lab`：谱面难度编排与分析。

各工具目录中提供了更详细的使用说明。成绩历史和个人记录保存在本机，仅供本地查看。
