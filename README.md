# ManiaForge Engine

An open-source Rust workspace for reading osu!mania `.osu` charts and estimating chart difficulty. It uses only the chart text supplied by the caller; no proprietary datasets are bundled.

## Workspace

- `mania-parser`: parses metadata, mania key count, timing points (red BPM and green SV), taps, holds, malformed-line warnings, and deterministic canonical serialization.
- `mania-difficulty`: calculates per-column strain and separate density, chord, hand-movement, jack, and hold components with event and section evidence. Reports use schema version 1 and include per-event contributions plus the peak section for every nonzero skill. Each skill is the peak section strain times its configured weight divided by normalization, and star rating is the Euclidean norm of those five weighted components. Per-lane density uses exponentially decayed inverse gaps; jacks are repeated-lane events; chord load counts simultaneous notes; movement is normalized centroid distance between event groups; hold load is capped duration relative to the decay window. This is a documented local heuristic, not an official game rating.
- `mania-cli`: `maniaforge difficulty FILE.osu|FILE.json [--json]`, `maniaforge difficulty --synthetic sparse|dense|chords|jacks [--json]`, `maniaforge inspect|sr|pp|batch-scan FILE.osu [--json]`, and `maniaforge bench [OBJECTS]`.
- `mania-chart-converter`: loss-aware conversion between osu!mania `.osu` and the workspace's serde `Chart` JSON format. Run `cargo run -p mania-chart-converter -- detect FILE` or `cargo run -p mania-chart-converter -- convert FILE --to json|osu [--strict] [--report FILE] [--output FILE]`. Unsupported osu sections and parser warnings appear in the JSON report; strict mode rejects warnings.

Run `cargo test --workspace`; build the CLI with `cargo build --release -p mania-cli`. Difficulty output is a transparent engineering estimate, not an official osu! score submission implementation. The parser accepts osu!mania files (Mode 3) with 1–18 columns, including common 4K–10K layouts.
