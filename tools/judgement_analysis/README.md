# 乐段击打时机分析

Ghost Race 每轮结算后会按本局实际判定事件，按固定谱面时间乐段统计提前数、滞后数和命中样本数；漏击单独统计，不计入偏差或命中样本。分析页也保留逐轨直方图和逐键记录，并显示本局应用的输入偏移。

偏差已按播放器使用的输入偏移完成修正。负数表示提前，正数表示滞后。可点击时间轴上的命中记录，在原谱面时间附近定位并带入建议片段；标记显示偏差毫秒和提前/滞后方向。漏击会标为“漏击”，没有偏差值。练习仍使用 Ghost Race 现有时间轴、循环和速度控制。

分析数据只写入当前浏览器会话存储，不会扩展本地或云端成绩记录。通过结算页的“本局乐段时机”入口打开本页。

运行统计与真实判定链路测试：

```sh
node tools/judgement_analysis/analysis.test.cjs
node tools/ghost_race/tests/judgement-ledger.test.cjs
```

具备 Playwright Chromium 的环境还可启动真实游戏并执行端到端冒烟：

```sh
python3 tools/judgement_analysis/smoke.py
```

主 README 的[实机手动冒烟步骤](../../README.md#实机手动冒烟)使用隔离的零偏移设置，检查一次提前、一次滞后、一次漏击以及时间轴定位。
