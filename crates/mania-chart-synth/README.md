# mania-chart-synth

A deterministic, seeded osu!mania chart-pattern synthesizer. Requests are versioned JSON with an explicit meter, BPM, duration, lane count, subdivisions, contiguous per-section density bounds, and allowed named motifs. Motif steps specify a subdivision tick, chord size, and optional hold length in ticks. The generator balances lane use, prevents same-lane hold overlap, honors grid timing and minimum spacing, and fails with a structured error when motif choices cannot satisfy minimum density.

Run `cargo run -p mania-chart-synth -- crates/mania-chart-synth/fixtures/synthetic.json` or pass `-` to read JSON from standard input. JSON output contains a parser-compatible chart, a versioned deterministic summary, per-beat density, motif provenance, and a structured validation report. Add `--format=osu` to emit osu!mania text that the ManiaForge parser can read directly.
