# 逐键偏差分析

Ghost Race 每轮结算后会按实际判定结果生成逐键记录，并显示本局应用的输入偏移。漏击记录保留谱面时间和轨道，命中偏差为空值。

偏差已按播放器使用的输入偏移完成修正。负数表示提前，正数表示滞后。每条非 Great 判定都可打开播放器，在原谱面时间附近定位，并带入建议片段。练习仍使用 Ghost Race 现有时间轴、循环和速度控制。

分析数据只写入当前浏览器会话存储，不会扩展本地或云端成绩记录。通过结算页中的“查看逐键偏差分析”入口打开本页。

运行统计与真实判定链路测试：

```sh
node tools/judgement_analysis/analysis.test.cjs
node tools/ghost_race/tests/judgement-ledger.test.cjs
```

具备 Playwright Chromium 的环境还可启动真实游戏并执行端到端冒烟：

```sh
python3 tools/judgement_analysis/smoke.py
```
