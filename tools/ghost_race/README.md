# Mania Ghost Race

Run a local timing race against a saved Mania replay or the generated perfect
line. The app is static HTML and JavaScript, served by Python's standard
library; it does not send chart or replay data anywhere.

From the repository root, launch it with:

```sh
python3 tools/ghost_race/serve.py
```

Open `http://127.0.0.1:8765/`. Choose one of the bundled Phrase Practice
difficulties or import a local osu!mania `.osu` chart. Choose **Edit this chart**
to open the local four-key editor with the selected chart. Choose the bundled
replay, import replay JSON/MFR1, or select **Perfect target**. Set the rate,
then start and use the lane keys shown on screen (S/D/K/L for 4K). The play
clock applies the selected rate to both chart notes and ghost events. Chart
and replay timestamps are aligned relative to the chart's first note.

The editor is served from the same local server at `/editor/`. It can export an
edited `.osu` copy or send that copy back into Ghost Race with **Open in Player**.

During a race, the page shows score and combo gaps, note-by-note timing,
timing distribution, and four chart sections. Ghost visibility can be
toggled without stopping its clock. Pause and restart are available at any
time. Each completed run saves automatically to the local Personal Records
store. You can also export JSON or a standalone HTML result card.

The chart menu includes **Evening Garden**, a short sample chart dedicated
under CC0 1.0. Start `python3 tools/personal_records/serve.py` in another
terminal to open the records dashboard at `http://127.0.0.1:8766/`.

The comparison score is a local practice scale (Great 1000, Good 700, OK 300,
Miss 0 per note), intended for side-by-side runs rather than official game
submission.

The bundled synthetic chart has three difficulty files and contains taps,
chords, and holds. `fixtures/phrase-perfect.json` is a local 4K replay aligned
to the original chart. The browser app also accepts `.osu` charts, JSON replay
objects (`keys` plus `events`), and MFR1 text replay files (`MFR1`, `keys=N`,
then `time_ms,column,down|up`).

Run the focused replay-alignment smoke with
`node tools/ghost_race/tests/smoke.test.cjs`.
