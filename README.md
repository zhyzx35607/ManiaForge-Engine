# ManiaForge Engine

ManiaForge Engine 是一套开源的 osu!mania 谱面工具，包含谱面分析、四键制谱、本地曲库和浏览器练习播放器。Rust 工作区提供解析、检查、转换和难度分析命令；浏览器工具由 Python 3 标准库提供服务，不需要安装前端依赖。文件和练习记录默认保存在本机。

## 功能

- **MIDI 制谱**：选择本机 MIDI 和旋律轨，查看轨道信息、试听旋律并预览四键分布；选择简单或标准密度及长音阈值，生成可由播放器加载的 osu!mania 谱面和 WAV 试听音频。
- **谱面处理**：解析、验证、规范化和比较谱面；支持 osu!mania、StepMania dance-single 与版本化 JSON 之间的转换，并提供难度分析工具。
- **本地游玩和练习**：浏览器播放器支持四键游玩、长按判定、时间轴 A/B 区间循环、端点微调、逐轮统计和结算后的乐段时机复盘。练习区间可反复播放并与练习速度同时使用，不会改写原谱文件。结算页可点“再来一次”，直接重开刚结束的歌曲和谱面难度，并沿用兼容的游玩设置，包括速度、练习区间、输入偏移和键位布局；新一局仍会正常记录成绩，也可按原有入口返回选歌。谱面与配套音频可从本地曲库选择；开始前可打开“按键布局”编辑各轨道按键、查看重复冲突、试听 10 秒或恢复默认。保存的布局写入玩家配置，并立即用于后续曲目。
- **曲库和歌单**：扫描本机曲目目录、试听歌曲片段并收藏歌曲；可创建、重命名歌单，把指定歌曲和谱面难度加入歌单后调整顺序。歌单启动会检查本地谱面和音频，缺失资源会明确提示并允许移除，不会自动换歌。结算页显示歌单进度并提供下一首和退出操作。自动续玩默认关闭，开启后可取消结算页倒计时。也可为歌曲导入 LRC 歌词。
- **成绩历史**：每次结算后在本机保存分数、准确率、连击、难度和游玩时间；可按歌曲、难度与日期筛选成绩，查看最佳成绩、最近成绩和最高分趋势。
- **辅助工具**：包括谱面编辑器、输入偏移校准、个人记录、逐键判定分析和难度编排等浏览器工具。
- **本地素材**：示例素材为原创或明确许可内容。请只导入和分享自己有权使用的 MIDI、谱面及音频。

## 安装与启动

浏览器工具需要 Python 3；Rust 命令行工具需要稳定版 Rust 和 Cargo。无需安装 JavaScript 前端套件。

### 一键启动曲库和播放器

在仓库根目录运行以下命令，打开 <http://127.0.0.1:8768/> 使用曲库；播放器运行在 <http://127.0.0.1:8765/>。结束时按 `Ctrl+C`，脚本会停止另一个服务。

```sh
python3 tools/ghost_race/serve.py &
PLAYER_PID=$!
trap 'kill "$PLAYER_PID" 2>/dev/null || true' EXIT
python3 tools/song_library/serve.py
```

曲库与歌单的界面操作及收藏、排序、结算续玩和重启恢复的实玩步骤见[本地曲库操作说明](tools/song_library/README.md)。

也可以分别启动服务：

```sh
python3 tools/song_library/serve.py
```

打开 <http://127.0.0.1:8768/>，添加本机曲目文件夹并扫描。曲库会读取 osu!mania 谱面及其 `AudioFilename` 指定的音频；选择曲目和难度后即可进入普通游玩。首次运行会索引仓库自带的 Loop Study 和 Paper Satellites 原创示例曲。

歌曲列表支持即时搜索，可匹配曲名、艺术家、谱师和难度名称；也可设置 osu!mania OD 范围（0–10），并按可用键数筛选。OD 范围只匹配带有 `OverallDifficulty` 元数据的 osu!mania 谱面。页面会显示命中歌曲数和谱面数，点“清空筛选”可恢复完整列表。筛选后仍可在歌曲卡片中选定具体谱面难度，再从详情直接启动游玩。首次运行会索引仓库自带的 Loop Study 和 Paper Satellites 示例曲库，无需先添加目录即可体验。

### 结算页直接重玩

1. 从曲库选择歌曲和谱面难度，按平时的设置开始游玩。
2. 首局结算出现后，点击“再来一次”。播放器会重新加载刚结束的歌曲和难度，并保留当前速度、练习片段、输入偏移及按键布局。
3. 完成第二局后会再次显示结算页，成绩历史会新增一条记录。需要换歌时，使用结算页原有的“返回选歌”入口。

“再来一次”会作为独立的一局运行，练习循环会在新局开始时停止，避免上一局的循环状态影响重玩。

已安装 Playwright 和 Chromium 后，可运行真实浏览器冒烟，使用本地 Loop Study 谱面完成两局，并核对重玩时歌曲、难度、成绩记录及返回选歌入口：

```sh
python3 tools/result_replay/smoke.py
```

在曲库歌曲列表中点击“试听”即可播放歌曲片段，也可暂停、调整音量或切换歌曲。谱面的 `PreviewTime`（毫秒）可指定试听起点；未设置时会自动选取片段。试听使用曲库中的原音频，开始正式游玩时仍从谱面正式起点加载。

在播放器顶部打开“按键布局与试听”，按提示为各轨道录入新键；重复按键会显示冲突，解决冲突后即可用当前布局试听 10 秒，确认后再保存，也可一键恢复默认键位。保存后从曲库启动曲目即可使用新布局，首次运行时曲库会索引仓库自带的示例曲目。

启动练习播放器：

```sh
python3 tools/ghost_race/serve.py
```

打开 <http://127.0.0.1:8765/>，使用 `S`、`D`、`K`、`L` 键或点击轨道游玩。循环练习示例位于 `tools/section_practice/fixtures`，素材许可见该目录的 [说明](tools/section_practice/fixtures/LICENSE.txt)。

练习难段时，在时间轴拖到起点并点“当前位置设为 A”，再拖到终点并点“当前位置设为 B”；所选范围会显示在时间轴上。A、B 两端都可按每次 100 毫秒前移或后移，快速收窄或扩展片段，最短范围为 250 毫秒。打开“循环播放”后点“开始练习”，播放到 B 点会回到 A 点开始下一轮；练习速度可选 `0.50×`、`0.75×`、`0.90×` 或 `1.00×`，同时作用于谱面与配套音频。练习中可关闭循环或点“退出循环”，本轮结束后停止；点“清除片段”会恢复整谱范围并关闭循环。练习循环和速度只影响本机播放，不会修改原谱文件。

### 校准按键输入偏移

启动练习播放器后，在练习设置区的“游戏设置”中点击“输入偏移校准”；也可直接运行校准入口：

```sh
python3 tools/input_calibration/serve.py
```

校准器会先播放 8 个预备拍，再播放 24 个测量拍；每听到一拍按一次空格或回车。页面逐拍显示时间差，并统计偏早、±15 毫秒内和偏晚的击键；至少记录 8 次后，以时间差中位数给出建议。测完可重新校准、应用建议或手动微调（−200 到 +200 毫秒），确认后保存到本机玩家设置。保存后点“进入原创短谱试玩”，选择“循环练习 · 原创短谱（CC0）”即可验证偏移已用于游玩；也可恢复默认值。偏移只校正判定输入时间，不会改变谱面音符时间。详细步骤见[输入偏移校准说明](tools/input_calibration/README.md)。

运行校准流程检查：

```sh
node tools/input_calibration/flow_smoke.test.cjs
```

启动成绩历史服务，并保持运行以接收曲库结算成绩：

```sh
python3 -m tools.score_history.cli serve
```

打开 <http://127.0.0.1:8769/> 查看成绩历史。曲库歌曲卡片和歌曲详情、播放器结算页均可打开成绩历史；历史页可按歌曲、难度和日期筛选，并展示个人最佳、最近成绩与最高分变化。刷新页面可读取新结算的记录。也可以用命令行筛选，例如：

```sh
python3 -m tools.score_history.cli list --song "窗沿的晨光" --difficulty "Normal" --from 2026-01-01 --json
```

省略筛选选项会列出全部成绩。执行 `python3 -m tools.score_history.cli --help` 或 `python3 -m tools.score_history.cli list --help` 查看简体中文帮助。

可用仓库内的 CC0 示例谱面复现一次真实游玩、结算和历史筛选验证（需要先按下方说明安装 Playwright 与 Chromium）：

```sh
PLAYWRIGHT_BROWSERS_PATH=/tmp/venv/browsers python3 tools/score_history/smoke.py
```

该冒烟会隔离成绩文件，启动播放器并实际游玩 `Evening Garden — Warmup`，等待结算写入 `/api/results`，刷新成绩历史后按歌曲和难度筛选，并核对记录、最佳分、最近分、游玩次数和最高分趋势。

记录默认沿用个人记录文件 `$XDG_DATA_HOME/maniaforge/personal-records.json`，未设置 `XDG_DATA_HOME` 时使用 `~/.local/share/maniaforge/personal-records.json`，已有个人记录会显示在历史页。设置 `MANIAFORGE_SCORE_HISTORY_FILE` 或 `MANIAFORGE_RECORDS_FILE` 可指定记录文件路径。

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

曲库支持收藏和连续歌单。添加歌曲时可指定谱面难度；结算后可以手动进入下一首或退出。自动续玩默认关闭，可在设置中启用。收藏、歌单和续玩偏好保存在本机；歌单数据位置可通过 `MANIAFORGE_PLAYLISTS_FILE` 设置。两首原创短曲的[歌单实玩冒烟步骤](tools/song_library/README.md#原创示例素材与手动冒烟)涵盖收藏、排序、结算续玩、取消倒计时和重启恢复；`python3 tools/song_library/smoke.py` 会在真实 Chromium 中自动游玩并验证这些流程。

曲目详情页可以导入本机 `.lrc` 歌词；进入播放器后启用歌词显示。歌词依音频时间定位，也可按歌曲调整毫秒偏移。播放器顶部的输入偏移校准会根据节拍敲击给出建议，偏移只用于判定输入，不会改动谱面。

Ghost Race 每轮结算后可点击“查看逐键偏差分析”进入分析页；页内“本局时机”按固定谱面时间乐段汇总本局实际判定。点击乐段可查看早击、晚击、命中样本和漏击数量；单个命中标记也可点击定位到对应谱面时间继续练习。偏差以毫秒显示，负数表示提前、正数表示滞后；漏击单独计数，不伪造时间偏差。本首歌没有有效击打时显示空结果，开始新一局会清除上一局复盘数据。该功能只分析当前一局，不建立长期记录。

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

实机冒烟可用隔离的 `+25 ms` 输入偏移设置启动播放器。终端执行以下命令，并保持服务运行：

```sh
SMOKE_SETTINGS_DIR=$(mktemp -d)
printf '{"timing_offset_ms":25}\n' > "$SMOKE_SETTINGS_DIR/settings.json"
MANIAFORGE_SETTINGS_PATH="$SMOKE_SETTINGS_DIR/settings.json" \
MANIAFORGE_RECORDS_FILE="$SMOKE_SETTINGS_DIR/records.json" \
python3 tools/ghost_race/serve.py
```

打开 <http://127.0.0.1:8765/>，确认当前输入偏移为 `+25 ms`，选择 Ghost Race 的“完美目标线”对手并上传 `tools/judgement_analysis/fixtures/hit-timing-two-sections.osu`。开始前关闭默认开启的“循环播放”。玩家时间轴会把谱面起始音符归一到 `0 ms`；六个音符位于 `0、2000、7000、10000、11000、12000 ms`，前 3 个在第一个固定 10 秒乐段，后 3 个在第二个乐段。每段的前两个音符分别用于早击和晚击，第三个音符留作漏击。自动冒烟使用相对目标时间约 `+10 ms` 和 `+70 ms` 的按键输入，在 `+25 ms` 偏移下记录约 `提前 15 ms` 和 `滞后 45 ms`；手动按键误差较大时，以结算标记的方向和实际按键先后为准。结算后点击“查看逐键偏差分析”，确认分析页标题为“本局时机”，两个乐段各显示早击 1、晚击 1、命中样本 2、漏击 1；时间轴应显示带方向的毫秒标记和不带偏差值的漏击标记。点击乐段查看明细，再点击命中标记确认播放器定位到对应音符附近，并且仍保留本局结算结果。重新开始但不按任何键并完成短谱，确认页面显示无有效击打提示且不残留上一局统计。完成后按 `Ctrl+C` 结束服务，再在原终端执行 `rm -r "$SMOKE_SETTINGS_DIR"` 清理临时设置目录。

可用仓库自带的原创曲目“窗沿的晨光”体验歌词导入：分别在两个终端启动曲库和播放器，将 `tools/lrc_lyrics/fixtures` 添加为曲库目录并扫描；在歌曲详情中选择 `skyline-demo.lrc` 预览并保存，再启动该曲目。播放器中勾选“显示歌词”，按 `S`、`D`、`K`、`L` 游玩。演示谱面、WAV、LRC 和 CC0 授权说明都在 `tools/lrc_lyrics/fixtures`，无需下载外部歌曲或歌词。播放器使用音频当前播放时间定位歌词；暂停菜单可以保存该歌曲的歌词提前/延后毫秒数。

## 用户帮助与常见操作

### 启动本地服务

从仓库根目录分别在终端运行以下命令，并保持终端运行。播放器、曲库和成绩历史页面的地址分别是 <http://127.0.0.1:8765/>、<http://127.0.0.1:8768/> 和 <http://127.0.0.1:8769/>。

```sh
python3 tools/ghost_race/serve.py
python3 tools/song_library/serve.py
python3 -m tools.score_history.cli serve
```

三个服务需要在各自的终端启动，按 `Ctrl+C` 可停止对应服务。

### 导入谱面和音频

- 播放器的“导入 Mania 谱面”文件选择器接受本地 `.osu` 文件，也可以直接选择页面提供的示例谱面。
- 曲库选择“添加本机曲目文件夹并扫描”后，会读取其中的 osu!mania `.osu`、StepMania `.sm` 或规范 JSON 谱面，以及谱面 `AudioFilename` 指定的本地音频。曲库不会复制导入文件，并且 `.sm` 和规范 JSON 会在启动时转换为可游玩的 `.osu`。
- 按上述相对路径使用示例素材时，请从仓库根目录启动播放器和曲库。导入自己的素材前请确认谱面和音频位于仍然可访问的本机路径。

### 导入回放并分析

播放器的“导入 MFR1 / 回放 JSON”可选择 `.mfr`、`.mfr1` 或 JSON 回放，也可以选择“完美目标线”。JSON 回放需要包含 `keys` 和 `events`，每个事件包含 `time_ms`、`column` 以及 `down` 或 `up` 的 `action`。MFR1 文本以 `MFR1` 开头，随后声明 `keys=N`，再按 `time_ms,column,down|up` 列出事件。

Rust 分析器要求工作区 JSON 谱面。谱面仍是 `.osu` 或 `.sm` 时，先转换为 JSON，再运行分析命令：

```sh
cargo run -p mania-chart-convert -- convert CHART.osu --to json --output CHART.json
cargo run -p mania-replay-analysis -- analyze CHART.json REPLAY.json
cargo run -p mania-replay-analysis -- analyze CHART.json REPLAY.mfr [CONFIG.json]
cargo run -p mania-replay-analysis -- inspect REPLAY.json
```

`inspect` 只接受 JSON 回放。分析器没有独立的 `--help` 选项，参数错误时会输出 usage。配置样例位于 `crates/mania-replay-analysis/fixtures/config.json`。

### 查看帮助和排查常见问题

- Rust 命令行帮助可运行 `cargo run -p mania-cli -- --help`，成绩历史帮助可运行 `python3 -m tools.score_history.cli --help`，播放器服务帮助可运行 `python3 tools/ghost_race/serve.py --help`。
- 如果页面无法打开，确认服务是从仓库根目录启动且对应端口没有被其他进程占用。需要更换端口时可先运行服务的 `--help` 查看可用选项。
- 曲库没有显示新谱面时，重新扫描已登记的目录，并确认谱面中的 `AudioFilename` 指向存在的本地音频。
- 分析器提示输入格式错误时，确认 chart 参数是转换后的 JSON，回放参数是包含 `keys` 和 `events` 的 JSON 或有效 MFR1 文本，并检查文件后缀是否为 `.mfr`。

## 构建与检查

构建 Rust 命令行工具：

```sh
cargo build --release -p mania-cli
cargo run -p mania-cli -- --help
```

命令行帮助以简体中文列出谱面检查、难度分析、转换和批量扫描等命令；成绩历史命令可运行 `python3 -m tools.score_history.cli --help` 查看。

Rust 回放分析器 `mania-replay-analysis` 与浏览器逐键偏差分析是独立工具。它使用工作区 JSON 谱面格式和 JSON 或 MFR1 回放；不能直接读取 `.osu` 谱面，需先将谱面转换为 JSON。分析及 JSON 回放检查命令如下：

```sh
cargo run -p mania-replay-analysis -- analyze CHART.json REPLAY.json
cargo run -p mania-replay-analysis -- analyze CHART.json REPLAY.mfr [CONFIG.json]
cargo run -p mania-replay-analysis -- inspect REPLAY.json
```

`inspect` 只接受 JSON 回放。运行该分析器的 Rust 测试：

```sh
cargo test -p mania-replay-analysis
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
- `crates/mania-replay-analysis`：将工作区 JSON 谱面与 JSON 或 MFR1 回放进行对齐分析的独立 Rust CLI。
- `tools/midi_chart_maker`：本地 MIDI 轨道读取、四键制谱、合成音频与冒烟检查。
- `tools/ghost_race`、`tools/section_practice`：浏览器播放器、区间循环和练习统计。
- `tools/song_library`、`tools/playlists`：本地曲库、收藏和歌单。
- `tools/score_history`：按歌曲、难度和日期查询结算成绩，并展示成绩趋势。
- `tools/chart_editor`、`tools/personal_records`、`tools/judgement_analysis`：谱面编辑、个人记录和逐键判定分析。
- `tools/lrc_lyrics`、`tools/input_calibration`：同步歌词和输入偏移校准。
- `tools/keybinding_editor`：编辑、试听和保存各轨道按键布局。
- `tools/difficulty_arranger`、`tools/difficulty_lab`：谱面难度编排与分析。

各工具目录中提供了更详细的使用说明。成绩历史和个人记录保存在本机，仅供本地查看。
