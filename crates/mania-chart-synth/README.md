# mania-chart-synth

Deterministic mania chart synthesis from JSON onset events. Run `cargo run -p mania-chart-synth -- crates/mania-chart-synth/fixtures/synthetic.json` or pass `-` to read JSON from standard input. Output contains the chart and per-onset placement decisions.

The request has a `profile` with `lanes`, `seed`, `beat_length_ms`, `start_ms`, `beats`, `subdivision`, `target_notes_per_beat`, `max_notes_per_beat`, `minimum_spacing_ms`, `difficulty`, and `allowed_patterns`. Patterns are `single` and `chord`. `onsets` contains absolute `time_ms` values and optional nonnegative `strength` values.
