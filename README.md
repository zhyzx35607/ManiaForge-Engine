# ManiaForge Engine

An open-source Rust workspace for reading osu!mania `.osu` charts and estimating chart difficulty. It uses only the chart text supplied by the caller; no proprietary datasets are bundled.

## Workspace

- `mania-parser`: parses metadata, mania key count, timing points (red BPM and green SV), taps, holds, malformed-line warnings, and deterministic canonical serialization.
- `mania-difficulty`: calculates per-column strain and separate density, chord, hand-movement, jack, and hold components with event and section evidence. Reports use schema version 1 and include per-event contributions plus the peak section for every nonzero skill. Each skill is the peak section strain times its configured weight divided by normalization, and star rating is the Euclidean norm of those five weighted components. Per-lane density uses exponentially decayed inverse gaps; jacks are repeated-lane events; chord load counts simultaneous notes; movement is normalized centroid distance between event groups; hold load is capped duration relative to the decay window. This is a documented local heuristic, not an official game rating.
- `mania-cli`: `maniaforge difficulty FILE.osu|FILE.json [--json]`, `maniaforge difficulty --synthetic sparse|dense|chords|jacks [--json]`, `maniaforge inspect|sr|pp|batch-scan FILE.osu [--json]`, and `maniaforge bench [OBJECTS]`.
- `tools/timing_calibration`: `python3 tools/timing_calibration/serve.py` opens a local click-track wizard. Its saved timing preference is consumed by `mania-judgement run FIXTURE.json`; positive values delay expected chart events. See [the calibration walkthrough](examples/timing_calibration/README.md).
- `mania-chart-converter`: loss-aware conversion between osu!mania `.osu`, StepMania `.sm` dance-single, and a versioned canonical JSON format. Run `cargo run -p mania-chart-converter -- detect FILE` or `cargo run -p mania-chart-converter -- convert FILE --to json|osu|sm [--strict] [--report FILE] [--output FILE]`. Source and target losses appear in the versioned JSON report.
- `difficulty-arranger`: `maniaforge arrange FILE.osu --preset gentle|easy --output EASIER.osu` keeps phrase anchors, complete retained long notes, and the original audio and timing sections. See [tools/difficulty_arranger/README.md](tools/difficulty_arranger/README.md) for the musical rules and bundled playable example.
- `ghost-race`: `python3 tools/ghost_race/serve.py` launches a local browser practice race against a replay or perfect target, with timing and section comparisons and JSON/HTML result-card export. See [tools/ghost_race/README.md](tools/ghost_race/README.md).

Run `cargo test --workspace`; build the CLI with `cargo build --release -p mania-cli`. Difficulty output is a transparent engineering estimate, not an official osu! score submission implementation. The parser accepts osu!mania files (Mode 3) with 1–18 columns, including common 4K–10K layouts.
