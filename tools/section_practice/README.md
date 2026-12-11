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

To check just the live A/B controls and an actual loop without the longer
round of automated key inputs, run:

```sh
python3 tools/section_practice/smoke.py --loop-only
```

On 2026-12-11, the focused check passed in Chromium with the bundled **Loop
Study** chart. It displayed A=`00:11.2` and B=`00:13.0`, showed that range on
the timeline, accepted both endpoints' 100 ms nudges, and clearing the
selection restored the full chart and switched looping off. With the range
restored and looping enabled at
`0.75×`, playback sought from `13,420 ms` and `13,573 ms` back to exactly
`11,250 ms`; the recorded interval was `5,106.7 ms`. The selected speed was
present on both seeks. The chart SHA-256 was
`8263e1729020e1a05f704186a72c8f983355a57eb455c4ce44ed607a99396dd8` and the
audio SHA-256 was
`dfad2b9d39e1dd7d84ec3d5a5aa68cc5f27bc5dc3687f069078457707480bb08`.
These hashes make it possible to confirm that the verification did not modify
the source chart or its audio.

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
