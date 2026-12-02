# mania-pattern-classifier

Deterministic, rule-based segmentation of osu!mania charts. Run `cargo run -p mania-pattern-classifier -- classify chart.osu` or pipe chart JSON with `classify -`. Output is a stable JSON classification containing event ranges, typed labels, feature evidence, and section fingerprints. `compare HASH_A HASH_B` compares fingerprint strings.

Fingerprint semantics v1 remove absolute start offset, rank lanes by ascending source lane identifier, and retain relative millisecond gaps, hold durations, and hold status. Thus lane renaming preserves fingerprints when it preserves event lane relationships. Timing is not tempo-normalized: proportional timing changes produce different fingerprints. The hash is versioned FNV-1a 64-bit; it is a compact structural identifier, not a cryptographic digest.

For temporal evidence on typed lane events, use `analyze INPUT.json` with an input document shaped as follows:

```json
{
  "schema_version": 1,
  "chart": {
    "keys": 4,
    "events": [
      { "time_ms": 0, "lane": 0 },
      { "time_ms": 125, "lane": 1 },
      { "time_ms": 250, "lane": 0 }
    ]
  }
}
```

This command returns versioned features and evidence intervals for streams, jacks, rolls, and hand changes. Event times use integer milliseconds and lanes are zero-based.

For occupancy, onset-spacing, chord, lane-repetition, stream, jack, jump, hand-lock, roll, lane-transition, handstream, trill, chordjack, and dense-transition classifications over configurable event windows, run `cargo run -p mania-pattern-classifier -- windowed chart.json [--window-ms 500]`. Thresholds include `--minimum-stream-nps`, `--minimum-jack-ratio`, `--minimum-hand-lock-ratio`, `--minimum-roll-transitions`, and `--minimum-lane-transitions`. `--time-range-keyed` emits a JSON object keyed by each segment's `start-end` millisecond range. The standard versioned JSON report uses `report_schema: "mania-pattern-classification"` and includes schema and feature versions, per-label and aggregate per-segment confidence, evidence, and diagnostics for chart warnings, ambiguous segments, and low-confidence segments. Malformed hit-object semantics produce a `malformed_chart` diagnostic in the same report before the CLI exits with an error status. Extraction processes only occupied windows, even when events are far apart. `windowed -` reads canonical chart JSON from standard input.

`fixtures/pattern-sequences.json` contains separated jack, stream, chord, and trill motifs for CLI inspection. Run `cargo run -p mania-pattern-classifier -- windowed crates/mania-pattern-classifier/fixtures/pattern-sequences.json` to emit its versioned report. Run `cargo bench -p mania-pattern-classifier --bench generated_charts` for generated jack, stream, chord, and trill workloads with elapsed time, event throughput, and per-label counts.

The `classify` API accepts charts with 1–32 lanes, up to 1,000,000 events, and event times within 24 hours. It rejects unsorted events, invalid lanes, negative timestamps, and inconsistent hold ranges. Section evidence includes deterministic feature values, thresholds, support flags, and a confidence score. Motif precedence is jack, roll, bracket, chord stream, hand transition, stair, then mixed. `bracket` identifies simultaneous notes on distinct lanes, while `stair` identifies at least four consecutive notes stepping one lane in a consistent direction.

Verify the versioned CLI fixture with `cargo run -p mania-pattern-classifier -- windowed crates/mania-pattern-classifier/fixtures/pattern-sequences.json`. Repeating the command produces byte-stable JSON. Use `cargo run -p mania-pattern-classifier -- classify chart.json` for section-level motif output.
