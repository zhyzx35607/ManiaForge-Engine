# ManiaForge Engine

ManiaForge Engine 是一套开源的 osu!mania 谱面工具，包含谱面分析、四键制谱、本地曲库和浏览器练习播放器。Rust 工作区提供解析、检查、转换和难度分析命令；浏览器工具由 Python 3 标准库提供服务，不需要安装前端依赖。文件和练习记录默认保存在本机。

## 功能

- **MIDI 制谱**：选择本机 MIDI 和旋律轨，查看轨道信息、试听旋律并预览四键分布；选择简单或标准密度及长音阈值，生成可由播放器加载的 osu!mania 谱面和 WAV 试听音频。
- **谱面处理**：解析、验证、规范化和比较谱面；支持 osu!mania、StepMania dance-single 与版本化 JSON 之间的转换，并提供难度分析工具。
- **本地游玩和练习**：浏览器播放器支持四键游玩、长按判定、A/B 区间循环、逐轮统计和结算后的乐段时机复盘。谱面与配套音频可从本地曲库选择。
- **曲库和歌单**：扫描本机曲目目录、收藏歌曲、选择难度并编排歌单；也可为歌曲导入 LRC 歌词。
- **辅助工具**：包括谱面编辑器、输入偏移校准、个人记录、逐键判定分析和难度编排等浏览器工具。
- **本地素材**：示例素材为原创或明确许可内容。请只导入和分享自己有权使用的 MIDI、谱面及音频。

## 安装与启动

浏览器工具需要 Python 3；Rust 命令行工具需要稳定版 Rust 和 Cargo。无需安装 JavaScript 前端套件。

启动本地曲库：

```sh
python3 tools/song_library/serve.py
```

打开 <http://127.0.0.1:8768/>，添加本机曲目文件夹并扫描。曲库会读取 osu!mania 谱面及其 `AudioFilename` 指定的音频；选择曲目和难度后即可进入普通游玩。

启动练习播放器：

```sh
python3 tools/ghost_race/serve.py
```

打开 <http://127.0.0.1:8765/>，使用 `S`、`D`、`K`、`L` 键或点击轨道游玩。循环练习示例位于 `tools/section_practice/fixtures`，素材许可见该目录的 [说明](tools/section_practice/fixtures/LICENSE.txt)。

也可以在一个终端中同时启动曲库和播放器，按 `Ctrl+C` 结束两个服务：

```sh
python3 tools/ghost_race/serve.py &
MANIAFORGE_PLAYER_PID=$!
trap 'kill "$MANIAFORGE_PLAYER_PID" 2>/dev/null || true' EXIT
python3 tools/song_library/serve.py
```

## 从 MIDI 生成四键谱面

制谱命令不依赖额外 Python 套件或商业音源。先查看 MIDI 的轨道编号、名称和音符数；轨道编号从 1 开始。然后选择旋律轨、难度和长音阈值：

```sh
python3 -m tools.midi_chart_maker.cli inspect tools/midi_chart_maker/examples/original-melody.mid
python3 -m tools.midi_chart_maker.cli generate tools/midi_chart_maker/examples/original-melody.mid --track 2 --difficulty easy --hold-threshold-ms 250 --output-dir /tmp/maniaforge-midi-demo --title "原创旋律示例" --artist "ManiaForge"
python3 -m tools.midi_chart_maker.cli generate tools/midi_chart_maker/examples/original-melody.mid --track 2 --difficulty hard --hold-threshold-ms 250 --output-dir /tmp/maniaforge-midi-demo --title "原创旋律示例" --artist "ManiaForge"
```

`easy` 和 `hard` 分别生成较低和较高的音符密度；超过阈值的 MIDI 音符会转成长按。每档谱面配有合成 WAV 音频，命令会显示生成结果和四键分布。示例 MIDI 第 2 轨是旋律轨，并包含速度变化；原创素材采用 CC0 许可，见 [示例许可](tools/midi_chart_maker/examples/LICENSE.txt)。

也可以从曲库页面顶部进入“本地 MIDI 制谱”：选择 MIDI 后试听轨道，设置旋律轨、难度和长音阈值，再查看按键分布并生成文件。将生成文件放入已登记的曲库目录并重新扫描，即可从曲库正常加载和游玩。

运行转换冒烟检查：

```sh
python3 tools/midi_chart_maker/smoke.py
```

该检查会读取原创 MIDI，核对速度变化前后的音符时间，实际生成两档谱面与 WAV，并确认长按、键位分布和曲库索引结果。

## 其他练习功能

曲库支持收藏和连续歌单。添加歌曲时可指定谱面难度；结算后可以手动进入下一首或退出。自动续玩默认关闭，可在设置中启用。收藏、歌单和续玩偏好保存在本机；歌单数据位置可通过 `MANIAFORGE_PLAYLISTS_FILE` 设置。两首原创短曲的[歌单实玩冒烟步骤](tools/song_library/README.md#原创示例素材与手动冒烟)涵盖排序、续玩、取消倒计时和重启恢复。

曲目详情页可以导入本机 `.lrc` 歌词；进入播放器后启用歌词显示。歌词依音频时间定位，也可按歌曲调整毫秒偏移。播放器顶部的输入偏移校准会根据节拍敲击给出建议，偏移只用于判定输入，不会改动谱面。

Ghost Race 每轮结算后可以打开“本局乐段时机”，按固定乐段汇总本局真实命中的提前数、滞后数和命中样本数，漏击单独计数且不计入时间偏差。时间轴上的判定可点击回到该谱面时间继续练习；标签显示提前或滞后方向及毫秒偏差。统计数据只在当前浏览器会话中保存。

首次运行真实浏览器冒烟前，安装 Playwright 与 Chromium：

```sh
python3 -m pip install playwright
PLAYWRIGHT_BROWSERS_PATH=/tmp/venv/browsers python3 -m playwright install chromium
```

运行逐键分析的统计测试和真实浏览器冒烟：

```sh
node tools/judgement_analysis/analysis.test.cjs
node tools/ghost_race/tests/judgement-ledger.test.cjs
python3 tools/judgement_analysis/smoke.py
```

### 实机手动冒烟

实机冒烟可用隔离的零偏移设置启动播放器。在终端执行以下命令，并保持服务运行：

```sh
SMOKE_SETTINGS_DIR=$(mktemp -d)
printf '{"timing_offset_ms":0}\n' > "$SMOKE_SETTINGS_DIR/settings.json"
MANIAFORGE_SETTINGS_PATH="$SMOKE_SETTINGS_DIR/settings.json" \
MANIAFORGE_RECORDS_FILE="$SMOKE_SETTINGS_DIR/records.json" \
python3 tools/ghost_race/serve.py
```

打开 <http://127.0.0.1:8765/>，确认当前输入偏移为 `0 ms`，选择 Ghost Race 的 target 对手并上传 `tools/judgement_analysis/fixtures/judgement-short.osu`。开始前关闭默认开启的“循环播放”。玩家时间轴会把谱面起始音符归一到 `0 ms`，三个音符位于 `0、1000、2000 ms`。开始后尽快在第一个音符附近按 `S`，在时间轴接近 `970 ms` 时等第二个音符经过判定线约 `70 ms` 后按 `D`，故意漏掉第三个音符。结算时打开“本局乐段时机”，检查同一乐段显示提前 1、滞后 1、样本 2、漏击 1；时间轴应显示带方向的毫秒标记和无偏差的漏击标记。点击任一命中标记，确认播放器定位到该音符附近并保留本局结算结果。完成后按 `Ctrl+C` 结束服务，再在原终端执行 `rm -r "$SMOKE_SETTINGS_DIR"` 清理临时设置目录。

可用仓库自带的原创曲目“窗沿的晨光”体验歌词导入：分别在两个终端启动曲库和播放器，将 `tools/lrc_lyrics/fixtures` 添加为曲库目录并扫描；在歌曲详情中选择 `skyline-demo.lrc` 预览并保存，再启动该曲目。播放器中勾选“显示歌词”，按 `S`、`D`、`K`、`L` 游玩。演示谱面、WAV、LRC 和 CC0 授权说明都在 `tools/lrc_lyrics/fixtures`，无需下载外部歌曲或歌词。播放器使用音频当前播放时间定位歌词；暂停菜单可以保存该歌曲的歌词提前/延后毫秒数。

## 构建与检查

构建 Rust 命令行工具：

```sh
cargo build --release -p mania-cli
```

运行 Rust 工作区和 MIDI 制谱检查：

```sh
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
cargo fmt --check
python3 tools/midi_chart_maker/smoke.py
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
- `tools/chart_editor`、`tools/personal_records`、`tools/judgement_analysis`：谱面编辑、个人记录和逐键判定分析。
- `tools/lrc_lyrics`、`tools/input_calibration`：同步歌词和输入偏移校准。
- `tools/difficulty_arranger`、`tools/difficulty_lab`：谱面难度编排与分析。

各工具目录中提供了更详细的使用说明。所有练习统计仅供本地查看，不会向游戏提交成绩。
