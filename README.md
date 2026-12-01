# ManiaForge Engine

An open-source Rust workspace for reading osu!mania `.osu` charts and estimating chart difficulty. It uses only the chart text supplied by the caller; no proprietary datasets are bundled.

## Workspace

- `mania-parser`: parses metadata, mania key count, timing points (red BPM and green SV), taps, holds, malformed-line warnings, and deterministic canonical serialization.
- `mania-difficulty`: calculates per-column strain and decomposed jack, chordjack, stream, jumpstream, handstream, tech, and LN indicators, plus aggregate star and PP estimates.
- `mania-cli`: `maniaforge inspect|sr|pp|batch-scan FILE.osu [--json]` and `maniaforge bench [OBJECTS]`.
- `mania-convert`: loss-aware conversion between osu!mania `.osu` and the workspace's serde `Chart` JSON format. Run `cargo run -p mania-convert -- detect FILE` or `cargo run -p mania-convert -- convert FILE --to json|osu [--strict] [--report FILE] [--output FILE]`. Unsupported osu sections and parser warnings appear in the JSON report; strict mode rejects warnings.

Run `cargo test --workspace`; build the CLI with `cargo build --release -p mania-cli`. Difficulty output is a transparent engineering estimate, not an official osu! score submission implementation. The parser accepts osu!mania files (Mode 3) with 1–18 columns, including common 4K–10K layouts.
