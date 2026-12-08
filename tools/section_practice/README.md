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
