# Calibration session walkthrough

This walkthrough uses generated clicks and a tiny synthetic judgment fixture. It needs no songs, charts, replays, or player data.

1. Run `python3 tools/timing_calibration/serve.py` from the repository root.
2. On the local screen, confirm the output device matches the one used for gameplay and select **Start with audio**.
3. Listen to the 8 warm-up clicks, then tap Space or Enter once per click through the 24 measured beats.
4. Review the early/late distribution and median suggestion. Run **Restart session** to compare another take.
5. Select **Preview suggestion** to read the expected chart-time shift. Select **Save recommendation to engine** to persist it.
6. Run `cargo run -p mania-judgement -- settings` to see the active engine preference.
7. Run `cargo run -p mania-judgement -- run examples/timing_calibration/late-tap.json`. A late tap at +38 ms is centered when the saved setting is +38 ms.
8. Select **Restore previous** in the screen, then run `cargo run -p mania-judgement -- settings` again to confirm the previous setting is active.

The sample fixture contains one note at 1000 ms and one input at 1038 ms. The runtime judgment calculation is signed as input time minus chart time. A positive timing setting delays the expected note, so +38 ms compensates the late input. The focused Rust test also verifies a −38 ms early sequence is compensated by a −38 ms setting.

The session timestamps and estimates remain in the browser's local storage. The engine preference is stored in the ManiaForge settings file and can be pointed at a workspace-local file with `MANIAFORGE_SETTINGS_PATH`.
