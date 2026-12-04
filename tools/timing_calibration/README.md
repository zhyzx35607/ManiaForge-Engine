# Tap-along timing calibration

Start the local screen and open it in a browser with one command:

```sh
python3 tools/timing_calibration/serve.py
```

The page generates a 100 BPM click track with Web Audio. It plays 8 warm-up clicks followed by 24 measured clicks. Use the same output device and route as gameplay, then tap Space or Enter once for each measured click. Restart at any time to repeat the session.

The distribution shows early and late taps. The suggested offset is their median, with median absolute deviation shown as a consistency guide. At least 8 measured taps are needed. Repeat sessions are compared and kept in local browser storage.

Preview describes how the suggestion would shift expected chart notes without changing the saved value. Save writes the `timing_offset_ms` preference read by the judgment runner. Restore previous returns to the value that was active before the last save. By default the setting lives in `~/.config/maniaforge/settings.json` on Linux and macOS, or the ManiaForge application settings directory on Windows. Set `MANIAFORGE_SETTINGS_PATH` to use a specific file.

The engine convention is `input time - chart time`: positive errors are late, and a positive setting shifts expected notes later. The estimate combines playback, input, browser scheduling, and player timing. It does not measure separate hardware latencies.

For a full manual walkthrough and a self-contained judgment fixture, see [examples/timing_calibration/README.md](../../examples/timing_calibration/README.md).
