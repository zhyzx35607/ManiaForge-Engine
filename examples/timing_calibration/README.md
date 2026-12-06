# 输入偏移判定示例

本示例使用一条程序生成的判定输入和单个音符，不依赖曲库、回放或音频资源。它验证保存的输入偏移会影响 ManiaForge 的 Rust 判定器。

1. 从仓库根目录运行 `python3 tools/input_calibration/serve.py`，在本机播放器中打开“输入偏移校准”。
2. 按页面说明跟随节拍敲击，也可直接使用本目录的确定性示例验证判定器。
3. 查看当前偏移：`cargo run -p mania-judgement -- settings`。
4. 运行示例：`cargo run -p mania-judgement -- run examples/timing_calibration/late-tap.json`。

示例音符位于 1000 毫秒，输入按键位于 1038 毫秒。设置偏移为 +38 毫秒后，判定器会从输入时间中减去 38 毫秒，使有效输入时差归零。偏移调整输入事件，不移动音符或节拍点；同理，−38 毫秒会补偿 38 毫秒的提前输入。设置默认位于用户配置目录，可用 `MANIAFORGE_SETTINGS_PATH` 指向工作区内文件。
