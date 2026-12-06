# Practice Setlist Builder

Run `python3 tools/setlist_builder/serve.py` and open <http://127.0.0.1:8767/>. The builder browses local `.osu`, `.sm`, and supported chart `.json` files without copying them, saves named sessions under `tools/setlist_builder/setlists/`, and can load the bundled **Phrase Practice Warm-up** sample. Use `--data-dir PATH` to choose a different local save folder.

Each chart keeps its own practice rate (0.50×–2.00×). The browser recognizes osu!, StepMania, and supported chart JSON files; the current practice viewer plays osu!mania `.osu` charts, so other formats are shown but cannot be added to a playable setlist. Missing paths remain in a saved setlist and are marked when it is reloaded, so you can locate the chart again or remove it. **Play setlist** opens the Ghost Race player with A/B selection, saved clips, loop practice, and per-round comparisons. Playlist playback starts with the full chart and advances after a single pass. Turn on looping to repeat a passage, then exit the loop after the current round to continue the setlist.

Run `python3 tools/setlist_builder/player_smoke.py` to verify the embedded player assets and two-chart auto-advance in Chromium. Run `python3 tools/section_practice/smoke.py` to exercise three rounds with real keyboard input and verify clip statistics and save/restore behavior. These browser checks require Playwright and its Chromium browser.

The default chart browser opens the bundled synthetic phrase charts. To browse a local collection, enter its folder path in the builder. No chart or audio files are imported or moved.
