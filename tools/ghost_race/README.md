# 小节循环练习

Ghost Race 是 ManiaForge Engine 附带的本地谱面练习播放器。它可以导入 osu!mania 谱面，在时间轴上圈选 A/B 片段，以 0.5、0.75、0.9 或 1.0 倍速度练习并循环播放；音乐、谱面推进、输入时刻和长按头尾使用同一谱面时钟。每轮结算显示速度、片段准确率、漏键、最高连击和相对上一轮的变化。练习成绩按速度独立分组保存，不进入普通成绩分组。谱面、回放、片段和成绩都留在本机。

## 启动

在仓库根目录运行：

```sh
python3 tools/ghost_race/serve.py
```

查看监听地址和端口选项：

```sh
python3 tools/ghost_race/serve.py --help
```

打开 <http://127.0.0.1:8765/>。默认载入 ManiaForge contributors 原创练习曲 **Loop Study**、4K 谱面 `tools/section_practice/fixtures/loop-study.osu` 和配套音乐 `loop-study.wav`。曲目和谱面均以 CC0 1.0 发布，许可见 [素材说明](../section_practice/fixtures/LICENSE.txt)，曲目内容与练习验证方式见 [Loop Study 说明](../section_practice/README.md)。也可以选择仓库内的乐句练习难度，或导入本地 `.osu` 谱面。

先在曲库歌曲详情选择 LRC 文件并导入保存，再从歌库启动该歌曲。播放器会按音频实际播放时间显示当前句和下一句；开启或关闭“显示歌词”不会影响谱面游玩。暂停、继续和片段练习重新定位后，歌词会跟随音频位置更新。暂停时可调整歌词毫秒偏移并按歌曲保存，设置留在本机。

## 练习片段

1. 在时间轴拖动播放位置，点击“当前位置设为 A”和“当前位置设为 B”圈选片段。片段长度按谱面位置自由设置；短谱可按整谱练习。
2. 选择练习速度并决定是否循环。每轮开始前会有 3 秒倒计时，按屏幕提示的键位，或点击轨道下方按键判定。长按音符需持续按住至尾判定；结算会按头尾中较差的判定记录该音符。
3. 每轮结果会显示练习速度、准确率、漏键和最高连击，并显示相较上一轮的变化。可暂停、恢复、重练本轮，或退出循环。暂停恢复、重新开始和循环下一轮都会从当前片段位置重新对齐音乐和谱面时钟。
4. 输入片段名称并保存。片段会按谱面指纹关联，记录 A/B 位置和练习速度；载入同一谱面时会自动恢复最近打开的片段，也可从“已保存片段”列表中选择其他片段。

页面保留对照轨迹、判定分布、成绩 JSON 和独立成绩卡。练习音频通过浏览器音频播放速度变速；Chromium 等提供 `preservesPitch` 属性的浏览器会启用保调，速度变化时保持音高，未提供该属性的浏览器会随速度改变音高。输入偏移校准仍按毫秒修正玩家输入，不移动原始谱面时间。每轮结算后可打开“逐键偏差分析”，查看各轨道的提前、滞后、漏击与命中分布；选择漏击或 OK 判定会在新标签页打开原谱面，并把建议 A/B 范围带入播放器。该分析只保存在当前浏览器会话中。也可以导入 MFR1 或回放 JSON，或者选择完美目标线作为对照。启动 `python3 tools/personal_records/serve.py` 可在 <http://127.0.0.1:8766/> 查看记录。

谱面编辑器位于 `/editor/`，可从播放器的“编辑谱面”入口打开；编辑后可将谱面送回播放器。练习判定是本地对照尺度（Great 1000、Good 700、OK 300、漏键 0），不代表游戏官方分数。

运行聚焦检查：

```sh
node tools/ghost_race/tests/smoke.test.cjs
node tools/practice_speed/clock.test.cjs
python3 tools/section_practice/smoke.py
```

浏览器端到端检查需要 Python Playwright 和 Chromium。可运行 `python3 -m pip install playwright`，再用 `PLAYWRIGHT_BROWSERS_PATH=/tmp/venv/browsers python3 -m playwright install chromium` 安装与测试脚本相同路径下的浏览器。
