# ManiaForge Engine

ManiaForge Engine 是一套开源的 osu!mania 谱面分析与本地练习工具。项目用 Rust 解析谱面、分析难度并处理格式转换，也提供无需安装前端依赖的浏览器工具。谱面与成绩保存在本机；仓库中的示例谱和音频均为原创或明确许可的素材。

## 功能亮点

- **谱面解析与难度分析**：读取 osu!mania `.osu` 文件，分析分轨密度、和弦、手部移动、连打和长音负荷，并给出可追溯到事件与小节的结果。星级是透明的本地工程估算，不代表游戏官方定级。
- **格式转换与谱面检查**：在 osu!mania、StepMania dance-single 和版本化 JSON 之间转换，并报告转换中的信息损失；提供谱面规范化、验证、差异和生成工具。
- **小节循环练习**：在播放器时间轴标记 A/B 区间，设置速度并循环练习；每轮显示片段准确率、漏键、最高连击及与上一轮的差异。片段可按谱面保存并在下次打开时恢复。
- **Ghost Race 本地对练**：对照已保存演奏或理想目标线练习，查看逐键时差、统计和小节表现，并导出 JSON 或独立成绩卡。
- **配套浏览器工具**：包括谱面编辑器、个人记录看板、歌库、本地难度编排器和判定时差校准器。它们使用 Python 标准库提供本地页面，不需要额外前端依赖。
- **隐私与素材**：导入的谱面、回放和练习成绩默认留在本机；不要导入或分发你无权使用的谱面与音频。

## 安装与快速运行

Rust 工具需要稳定版 Rust 和 Cargo；浏览器工具需要 Python 3。克隆仓库后，在仓库根目录运行：

```sh
python3 tools/ghost_race/serve.py
```

然后打开 <http://127.0.0.1:8765/>。选择“循环练习示例 · CC0”，在时间轴用播放位置设置 A、B 点，打开循环并开始练习。可使用 S、D、K、L 键或点击轨道；完成片段后可重练、退出循环，或保存命名片段以便下次继续。示例附有 CC0 授权的原创谱面和同步合成音频。

构建命令行程序：

```sh
cargo build --release -p mania-cli
```

运行完整 Rust 工作区检查与 Python 歌库检查：

```sh
cargo test --workspace
python3 -m unittest tools.song_library.test_index tools.song_library.test_serve
```

## 工作区导航

- `crates/mania-parser`、`crates/mania-validation`：解析、规范化和验证 osu!mania 谱面。
- `crates/mania-difficulty`、`crates/mania-difficulty-rating`、`crates/mania-pp`：难度特征、星级估算和表现分析。
- `crates/mania-chart-converter`：osu!mania、StepMania 与版本化 JSON 的转换及损失报告。
- `crates/mania-cli`：命令行入口。常用命令为 `maniaforge inspect FILE.osu`、`maniaforge difficulty FILE.osu`、`maniaforge sr FILE.osu`、`maniaforge pp FILE.osu` 和 `maniaforge batch-scan FILE.osu`；在源码仓库中可用 `cargo run -p mania-cli --` 执行。
- `tools/section_practice`：片段范围和逐轮统计逻辑，以及 CC0 循环练习示例素材。
- `tools/ghost_race`：本地练习播放器与小节循环界面，使用 `python3 tools/ghost_race/serve.py` 启动。
- `tools/chart_editor`、`tools/personal_records`、`tools/song_library`：谱面编辑、练习记录和本地歌库。歌库可用 `python3 -m tools.song_library.cli scan CHART_FOLDER` 扫描已有曲库。
- `tools/difficulty_arranger`、`tools/difficulty_lab`：谱面难度编排与分析报告。
- `tools/timing_calibration`：本地判定偏移校准向导，运行 `python3 tools/timing_calibration/serve.py` 启动。

各工具的详细用法见其目录下的中文说明文档。所有难度、对练和成绩统计均用于本地练习与分析，不会向游戏提交成绩。
