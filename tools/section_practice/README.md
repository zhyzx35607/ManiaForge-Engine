# Loop Study practice sample

`loop-study.wav` is an original practice track by ManiaForge contributors. The
paired `loop-study.osu` file charts it as a four-key osu!mania map titled
**Loop Study**. Both files are dedicated under CC0 1.0. The complete license
notice is in [LICENSE.txt](fixtures/LICENSE.txt).

The 24-second chart contains tap notes and a 500 ms hold at 12 seconds. Ghost
Race loads this sample by default. The browser workflow check uses the
11.25–13-second section, including that hold, to verify speed selection, audio
and chart synchronization, pause and resume, hold-tail judgement, and
practice-score isolation:

```sh
python3 tools/section_practice/smoke.py
```

The check requires Playwright and Chromium. See the root README for setup
instructions.

## Use the loop in the browser

Start the local player with `python3 tools/ghost_race/serve.py` and open
<http://127.0.0.1:8765/>. Choose a chart, drag the timeline to the passage
start, and click **当前位置设为 A**; move to the passage end and click
**当前位置设为 B**. Use the A/B `−0.1 秒` and `+0.1 秒` buttons to adjust either
endpoint in 100 ms steps (the range must remain at least 250 ms).

**循环播放** is enabled by default. Click **开始练习** to start at A; when the
playhead reaches B it returns to A for the next round. Turn the switch off, or
click **退出循环**, to stop repeating after the current round. Select a practice
speed (`0.50×`, `0.75×`, `0.90×`, or `1.00×`) before starting; it can be used
with the loop and applies to both the chart timing and the sample audio. Click
**清除片段** to restore the full-chart range and disable looping.
