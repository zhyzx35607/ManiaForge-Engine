# ManiaForge Engine

ManiaForge Engine 是开源的 osu!mania 谱面分析、四键制谱和本地练习工具。Rust 程序负责谱面解析、检查、转换与难度分析；配套浏览器工具由 Python 标准库提供服务，无需安装前端依赖。谱面、导入文件和练习记录默认保存在本机。仓库示例为原创或明确许可的素材；难度星级是本地工程估算，不代表游戏官方定级。

## 功能

- **MIDI 制谱**：读取本机 MIDI 的轨道、速度变化和音符起止，选择旋律轨与简单或标准难度，生成播放器可用的四键 osu!mania 谱面和合成试听音频；支持轨道试听与按键分布预览。
- **谱面分析与转换**：分析分轨密度、和弦、连打和长音负荷；在 osu!mania、StepMania dance-single 与版本化 JSON 间转换，并提供规范化、验证、差异和生成工具。
- **本地游玩与循环练习**：通过浏览器播放谱面，可标记 A/B 小节区间并以 0.5、0.75、0.9 或 1.0 倍速循环。谱面音符、音频位置和长按判定使用同一时间轴；可查看每轮准确率、漏键和连击。
- **逐键分析与成绩记录**：比较已保存的演奏或理想目标线，查看逐键提前、滞后、漏击和命中分布，并从失误跳转到谱面时间或建议练习片段。
- **本地曲库与歌单**：扫描带谱面和配套音频的文件夹、收藏曲目，并为歌单指定谱面难度、调整顺序。启动前会检查文件是否可用；结算后可手动进入下一首或退出歌单。
- **辅助工具**：提供输入偏移校准、LRC 同步歌词、谱面编辑器、个人记录看板、难度编排器等本地浏览器工具。
- **素材与隐私**：不要导入或分发无权使用的谱面与音频。导入的 MIDI、谱面、回放和练习数据默认留在本机。

## 安装与快速运行

使用 Rust 工具需要稳定版 Rust 和 Cargo；浏览器工具需要 Python 3。无需安装前端套件。启动练习播放器：

```sh
python3 tools/ghost_race/serve.py
```

打开 <http://127.0.0.1:8765/>。可用 `S`、`D`、`K`、`L` 键或点击轨道游玩。循环练习示例位于 `tools/section_practice/fixtures`；在时间轴设置 A、B 点并开启循环。示例谱面与音频为原创 CC0 素材，许可见该目录的 [素材说明](tools/section_practice/fixtures/LICENSE.txt)。

在另一个终端启动本地曲库：

```sh
python3 tools/song_library/serve.py
```

打开 <http://127.0.0.1:8768/>，添加本机曲目文件夹并扫描。曲库识别 osu!mania 谱面及其 `AudioFilename` 指定的音频；从曲库选择难度即可进入普通游玩。

## 从 MIDI 生成四键谱面

制谱工具不需要商业音源或额外 Python 套件。轨道编号从 1 开始，可先查看 MIDI 曲名、轨道名称和音符数，再选择含旋律的轨道。`easy`（简单）和 `hard`（标准）两档控制音符密度；达到长音阈值的音符会生成游戏内长按。输出的每档 osu!mania 谱面都配有内置合成器生成的 WAV 音频。

仓库提供了原创 MIDI 示例，包含一条旋律轨以及从 120 BPM 变为 150 BPM 的速度变化。可用命令行生成两档谱面：

```sh
python3 tools/midi_chart_maker/examples/create_original_demo.py
python3 -m tools.midi_chart_maker.cli inspect tools/midi_chart_maker/examples/original-melody.mid
python3 -m tools.midi_chart_maker.cli generate tools/midi_chart_maker/examples/original-melody.mid --track 2 --difficulty easy --hold-threshold-ms 250 --output-dir /tmp/maniaforge-midi-demo --title "原创旋律示例" --artist "ManiaForge"
python3 -m tools.midi_chart_maker.cli generate tools/midi_chart_maker/examples/original-melody.mid --track 2 --difficulty hard --hold-threshold-ms 250 --output-dir /tmp/maniaforge-midi-demo --title "原创旋律示例" --artist "ManiaForge"
```

命令会显示选中轨道、按键分布和长按数量。也可先启动曲库，再点页面顶部的“本地 MIDI 制谱”进入导入页面：选择本机 MIDI 后，可以试听所选轨道、设置旋律轨和难度，并查看按键分布预览。网页生成时可直接选择已登记的曲库目录，完成后重新扫描即可从普通曲库入口加载新谱面；使用命令行时，将输出目录添加到曲库目录后扫描。示例 MIDI 与生成脚本为原创 CC0 素材，许可见 [示例许可](tools/midi_chart_maker/examples/LICENSE.txt)。

运行端到端转换冒烟检查：

```sh
python3 tools/midi_chart_maker/smoke.py
```

该检查会实际读取示例 MIDI、核对速度变化前后的音符时间，生成两档谱面和 WAV，并检查长按、四键分布及曲库索引是否识别配套音频。

## 曲库、歌词与练习记录

曲库可收藏曲目并创建连续歌单。添加歌单项时选择具体谱面难度；进入播放器后，结算页会显示进度，并可手动选择下一首或退出。自动续玩默认关闭，可在设置中开启并在倒计时结束前取消。收藏、歌单和续玩设置保存在本机；需要更换歌单数据位置时可设置 `MANIAFORGE_PLAYLISTS_FILE`。

曲库页面也支持为歌曲导入 LRC 歌词：打开曲目详情，选择本机 `.lrc` 文件并保存；进入播放器后启用歌词显示。可将 `tools/lrc_lyrics/fixtures` 加入曲库体验原创示例。歌词按音频播放时间定位，可按歌曲保存毫秒偏移，不会修改谱面或音频。

输入偏移校准入口位于播放器顶部。使用平时游玩的耳机和音频设备，跟随程序生成的节拍敲击；收集至少 8 次有效敲击后会显示中位数建议。偏移仅校正按键输入时间，不会改动谱面音符时间。

## 构建与检查

构建 Rust 命令行工具：

```sh
cargo build --release -p mania-cli
```

核心工作区检查与本地 MIDI 转换检查：

```sh
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
cargo fmt --check
python3 tools/midi_chart_maker/smoke.py
```

GitHub Actions 还会运行 Python、Node.js、浏览器交互和示例游玩检查；完整命令见 [CI 工作流](.github/workflows/ci.yml)。

## 工作区导航

- `crates/mania-parser`、`crates/mania-validation`：谱面解析、规范化与验证。
- `crates/mania-chart-converter`：osu!mania、StepMania 与版本化 JSON 转换。
- `crates/mania-difficulty`、`crates/mania-difficulty-rating`、`crates/mania-pp`：难度特征、星级估算与表现分析。
- `crates/mania-cli`：Rust 命令行工具，可用 `cargo run -p mania-cli -- inspect FILE.osu` 检查谱面。
- `tools/midi_chart_maker`：本地 MIDI 读取、轨道预览、双档四键制谱、合成音频与端到端检查。
- `tools/ghost_race`、`tools/section_practice`：浏览器播放器、循环练习和逐轮统计。
- `tools/song_library`、`tools/playlists`：本地曲库、收藏与歌单。
- `tools/chart_editor`、`tools/personal_records`、`tools/judgement_analysis`：谱面编辑、个人记录与逐键判定分析。
- `tools/lrc_lyrics`、`tools/input_calibration`：同步歌词与输入偏移校准。
- `tools/difficulty_arranger`、`tools/difficulty_lab`：谱面难度编排与分析报告。

各工具目录中的中文说明文档提供进一步用法。所有练习统计仅供本地使用，不会向游戏提交成绩。
