# ManiaForge Engine

ManiaForge Engine 是一套开源的 osu!mania 谱面分析与本地练习工具。项目用 Rust 解析谱面、分析难度并处理格式转换，也提供无需安装前端依赖的浏览器工具。谱面与成绩保存在本机；仓库中的示例谱和音频均为原创或明确许可的素材。

## 功能亮点

- **谱面解析与难度分析**：读取 osu!mania `.osu` 文件，分析分轨密度、和弦、手部移动、连打和长音负荷，并给出可追溯到事件与小节的结果。星级是透明的本地工程估算，不代表游戏官方定级。
- **格式转换与谱面检查**：在 osu!mania、StepMania dance-single 和版本化 JSON 之间转换，并报告转换中的信息损失；提供谱面规范化、验证、差异和生成工具。
- **小节循环练习**：在播放器时间轴标记 A/B 区间，可选 0.5、0.75、0.9 或 1.0 倍速度循环练习。音乐、音符位置、按键与长按头尾判定共用谱面毫秒时钟；暂停恢复和重练会重新对齐时钟。每轮显示速度、准确率、漏键和最高连击，练习成绩与普通成绩分组保存。
- **Ghost Race 本地对练**：对照已保存演奏或理想目标线练习，查看逐键时差、统计和小节表现，并导出 JSON 或独立成绩卡。
- **输入偏移校准**：在本地播放器中跟随程序生成的节拍敲键，查看每次敲击提前或延后多少，并用中位数估算建议；可试听、手动微调、恢复默认、保存并进入原创短谱试玩。
- **同步歌词**：可在歌库曲目详情导入、预览或移除本机 LRC 文件；游玩时显示当前句和下一句，歌词区域可以关闭。歌词位置跟随播放器真实音频时间，暂停、继续和片段跳转后会自动重新定位；提前或延后的毫秒偏移按歌曲保存，不改变现有谱面格式。
- **收藏与连续歌单**：在本地曲库收藏歌曲、按收藏筛选，并创建和整理歌单。歌单项保存具体谱面难度，支持重命名、添加、移除和排序；启动前会检查谱面和音频是否仍可用，缺失项会明确列出并允许移除。结算页显示歌单进度，可手动进入下一首或退出；默认关闭的自动续玩倒计时可随时取消。
- **逐键判定分析**：每轮结算后可按轨道查看提前、滞后、漏击与命中分布，查看本局应用的输入偏移，并从失误记录跳到谱面时间和建议片段。分析数据只保存在浏览器会话中。
- **配套浏览器工具**：包括谱面编辑器、个人记录看板、歌库、本地难度编排器和输入偏移校准器。它们使用 Python 标准库提供本地页面，不需要额外前端依赖。
- **隐私与素材**：导入的谱面、回放和练习成绩默认留在本机；不要导入或分发你无权使用的谱面与音频。

## 安装与快速运行

Rust 工具需要稳定版 Rust 和 Cargo；浏览器工具需要 Python 3。克隆仓库后，在仓库根目录运行：

```sh
python3 tools/ghost_race/serve.py
```

然后打开 <http://127.0.0.1:8765/>。选择“循环练习示例 · CC0”，在时间轴用播放位置设置 A、B 点，选择练习速度，打开循环并开始练习。可使用 S、D、K、L 键或点击轨道；长按音符需按住对应按键至尾判定。完成片段后可暂停恢复、重练、退出循环，或保存命名片段以便下次继续。默认示例使用 `tools/section_practice/fixtures/loop-study.osu` 和配套 `loop-study.wav`，均为原创 CC0 1.0 素材，许可见该目录的 [素材说明](tools/section_practice/fixtures/LICENSE.txt)。Chromium 等提供 `preservesPitch` 属性的浏览器会在变速时保留音高；未提供该属性的浏览器会随速度改变音高。也可从播放器顶部打开“输入偏移校准”，跟随节拍完成校准并保存，然后回到播放器试打原创短谱。

使用歌库导入歌曲的 LRC 歌词时，在另一个终端启动歌库：

```sh
python3 tools/song_library/serve.py
```

打开 <http://127.0.0.1:8768/>，把 `tools/lrc_lyrics/fixtures` 加入曲库，选择“窗沿的晨光”，在歌曲详情中点“选择 LRC 文件”，选择 `skyline-demo.lrc`，再点“导入并保存”。详情会列出歌词预览；从歌库启动曲目后，在 Ghost Race 中开启“显示歌词”。演示素材为原创 CC0 音频、谱面和歌词，说明见 [素材许可](tools/lrc_lyrics/fixtures/LICENSE.txt)。默认偏移为 0 时，可在音频播放时间 00:02、00:06 和 00:12 核对当前句与下一句：分别是“晨光顺着窗沿醒来”与“指尖敲亮一颗节拍”、“指尖敲亮一颗节拍”与“晨光顺着窗沿醒来”、“星光沿着掌心盛开”与“我们向着天边继续走”。播放过程中暂停再继续、拖动到新位置或进入 A/B 片段循环时，歌词都会按音频时间重新定位。暂停菜单中的“歌词提前 / 延后”以毫秒调整显示位置，点“保存偏移”后重新打开曲目，设置仍会保留。歌词设置保存在本机，不会写入谱面或音频文件。

## 收藏与连续歌单

在两个终端分别运行以下命令：

```sh
python3 tools/ghost_race/serve.py
```

```sh
python3 tools/song_library/serve.py
```

打开 <http://127.0.0.1:8768/>，把含有谱面与配套音频的本地文件夹加入曲库并扫描。在曲库中点歌曲的收藏按钮可收藏或取消收藏；收藏筛选只显示已收藏歌曲。创建歌单后，选择歌曲的具体难度加入歌单；可以重命名歌单、移除歌单项并调整顺序。歌单项绑定的是具体谱面难度，不会随当前难度选择变化。启动前会核对歌单项对应的本地谱面和音频；不可用项目会明确显示歌曲与难度，并可逐项移除。曲库不会静默跳到其他歌曲。

在 Ghost Race 的结算页可查看当前歌单进度、进入下一首或退出歌单。自动续玩默认关闭；打开后，结算页会短暂倒计时并自动载入下一首，倒计时期间可以取消。收藏、歌单顺序和自动续玩选项写入本地数据目录，重启曲库后仍会保留。需要更换收藏与歌单数据文件时，可设置 `MANIAFORGE_PLAYLISTS_FILE`。

### 两首原创短曲实玩冒烟

下面两首曲目及谱面均为 ManiaForge 原创 CC0 素材：Loop Study（`Four Lanes`，许可见 [素材说明](tools/section_practice/fixtures/LICENSE.txt)）和 Paper Satellites（`Daybreak`，许可见 [素材说明](tools/song_library/fixtures/paper-satellites/LICENSE.txt)）。在曲库的文件夹管理中分别加入 `tools/section_practice/fixtures` 与 `tools/song_library/fixtures/paper-satellites`，扫描后按以下步骤实际游玩：

1. 收藏 Loop Study 和 Paper Satellites；选择 Loop Study 的 `Four Lanes` 难度、Paper Satellites 的 `Daybreak` 难度并加入一个新歌单。
2. 调换两项顺序后启动歌单，确认第一首与排序一致。按 Ghost Race 页面提示的键位完成整曲游玩。
3. 在结算页确认显示 `1/2`，选择下一首；确认加载第二首指定难度，完成游玩并在结算页确认进度为 `2/2`。也可在结算页退出歌单，确认玩家不会继续切换曲目。
4. 打开自动续玩选项，重新从曲库启动歌单并游玩第一首至结算；等待倒计时自动载入第二首。再次从曲库启动歌单，在倒计时结束前取消，确认仍停留在当前结算页。
5. 关闭自动续玩，重新完成第一首并在结算页等待超过倒计时长度，确认不会自动切歌。重启服务，检查两首收藏、歌单名称、项顺序、指定难度和自动续玩选项均已恢复。

包含逐步操作、资源缺失检查和独立临时数据目录设置的完整手动流程见[曲库操作说明](tools/song_library/README.md#原创示例素材与手动冒烟)。

## 输入偏移与耳机

校准时请使用与游玩相同的音频设备、耳机和系统音频路径，并保持平时的音量。若希望降低音频输出延迟，可尝试有线耳机或设备提供的低延迟模式；如果平时使用蓝牙耳机，校准时也应使用同一蓝牙路径。页面先播放预备拍，再记录有效敲击与节拍的毫秒差，至少收集 8 次有效敲击后给出中位数建议。它反映播放路径、浏览器调度、输入设备与个人敲击时机的综合结果，不会单独测量某个硬件的延迟。

正偏移表示按键事件相对节拍偏晚；判定会从按键输入时刻减去该值，使输入时刻按相同毫秒数提前参与判定。负偏移会让判定输入时刻相应推后。偏移只校正输入事件，不改动谱面音符或节拍时间。保存后退出并重开本地播放器，当前值仍会从 ManiaForge 设置中读取。

构建命令行程序：

```sh
cargo build --release -p mania-cli
```

运行与 GitHub Actions 相同的工作区检查、校准设置测试及浏览器工具冒烟检查：

```sh
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
cargo fmt --check
python3 -m unittest tools.song_library.test_index tools.song_library.test_serve tools.setlist_builder.test_setlist_store tools.playlists.test_playlists tools.input_calibration.test_settings tools.personal_records.test_store
python3 -m unittest tools.lrc_lyrics.test_lrc
node tools/input_calibration/flow_smoke.test.cjs
node tools/ghost_race/tests/smoke.test.cjs
node tools/practice_speed/clock.test.cjs
node tools/personal_records/tests/grouping.test.cjs
node tools/judgement_analysis/analysis.test.cjs
node tools/ghost_race/tests/judgement-ledger.test.cjs
node tools/input_calibration/smoke.test.cjs
python -m pip install playwright
PLAYWRIGHT_BROWSERS_PATH=/tmp/venv/browsers python -m playwright install --with-deps chromium
PLAYWRIGHT_BROWSERS_PATH=/tmp/venv/browsers python tools/section_practice/smoke.py
PLAYWRIGHT_BROWSERS_PATH=/tmp/venv/browsers python tools/judgement_analysis/smoke.py
```

以上检查命令与 GitHub Actions CI 一致。逐键分析冒烟会实际演奏原创 CC0 短谱，检查提前、滞后、漏击、偏移设置、逐轨道统计和建议片段入口。

## 工作区导航

- `crates/mania-parser`、`crates/mania-validation`：解析、规范化和验证 osu!mania 谱面。
- `crates/mania-difficulty`、`crates/mania-difficulty-rating`、`crates/mania-pp`：难度特征、星级估算和表现分析。
- `crates/mania-chart-converter`：osu!mania、StepMania 与版本化 JSON 的转换及损失报告。
- `crates/mania-cli`：命令行入口。常用命令为 `maniaforge inspect FILE.osu`、`maniaforge difficulty FILE.osu`、`maniaforge sr FILE.osu`、`maniaforge pp FILE.osu` 和 `maniaforge batch-scan FILE.osu`；在源码仓库中可用 `cargo run -p mania-cli --` 执行。
- `tools/section_practice`：片段范围和逐轮统计逻辑，以及 CC0 循环练习示例素材。
- `tools/practice_speed`：播放器使用的谱面毫秒时钟、音频时间换算和重锚定函数。
- `tools/ghost_race`：本地练习播放器与小节循环界面，使用 `python3 tools/ghost_race/serve.py` 启动。
- `tools/playlists`：收藏、歌单项目顺序和自动继续选项的本地持久化，使用说明见 [歌单数据说明](tools/playlists/README.md)。
- `tools/lrc_lyrics`：LRC 时间标签解析、按音频时间定位当前/下一句、歌曲歌词偏移保存与原创同步歌词演示曲目。
- `tools/chart_editor`、`tools/personal_records`、`tools/song_library`：谱面编辑、练习记录和本地歌库。歌库可用 `python3 -m tools.song_library.cli scan CHART_FOLDER` 扫描已有曲库。
- `tools/difficulty_arranger`、`tools/difficulty_lab`：谱面难度编排与分析报告。
- `tools/input_calibration`：节拍输入偏移校准页与设置，通常由 Ghost Race 播放器顶部的“输入偏移校准”入口打开；也可运行 `python3 tools/input_calibration/serve.py` 启动。
- `tools/judgement_analysis`：Ghost Race 结算后的逐轨道偏差分布与失误定位页面，通过结算页的“查看逐键偏差分析”入口打开。

各工具的详细用法见其目录下的中文说明文档。所有难度、对练和成绩统计均用于本地练习与分析，不会向游戏提交成绩。
