# Practice Setlist Builder

Run `python3 tools/setlist_builder/serve.py` and open <http://127.0.0.1:8767/>. The builder browses local `.osu`, `.sm`, and supported chart `.json` files without copying them, saves named sessions under `tools/setlist_builder/setlists/`, and can load the bundled **Phrase Practice Warm-up** sample. Use `--data-dir PATH` to choose a different local save folder.

Each chart keeps its own practice rate (0.50×–2.00×). The browser recognizes osu!, StepMania, and supported chart JSON files; the current practice viewer plays osu!mania `.osu` charts, so other formats are shown but cannot be added to a playable setlist. Missing paths remain in a saved setlist and are marked when it is reloaded, so you can locate the chart again or remove it. **Play setlist** opens the existing Ghost Race practice viewer and reports setlist progress as charts finish.

The default chart browser opens the bundled synthetic phrase charts. To browse a local collection, enter its folder path in the builder. No chart or audio files are imported or moved.
