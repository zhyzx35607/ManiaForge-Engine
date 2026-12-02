# mania-performance

`mania-performance` analyzes parsed osu!mania charts using the deterministic `maniaforge-lane-strain-v1` model. The chart's key count controls lane validation, notes at identical timestamps are treated as simultaneous chords, and uninherited timing points produce right-continuous tempo segments that scale note density. Inherited scroll-velocity points do not alter difficulty timing.

Each section reports normalized density, chord, hand movement, jack, and hold contributions. Overall difficulty is the Euclidean norm of the weighted section-peak components. The optional `maniaforge-experimental-performance-v1` score applies accuracy, miss, and combo multipliers to a chart-length-scaled squared difficulty value. It is experimental and is not an official osu! rating.

Input JSON has `schema_version: 1`, a parsed `chart`, optional `config`, optional `hit_statistics`, and optional `performance_config`. A supplied `config.keys` must match the chart key count. Hit statistics must judge exactly the chart's object count.

```sh
cargo run -p mania-performance -- analyze crates/mania-performance/fixtures/timing-change.json
cargo run -p mania-performance -- benchmark
cargo bench -p mania-performance --bench chart_profiles
cargo run -p mania-performance -- pp crates/mania-performance/fixtures/pp-perfect.json
```

## Explainable PP model

The `pp` command consumes explicit `difficulty`, `object_count`, and `length_bonus` chart attributes plus score `accuracy`, `misses`, and `max_combo`. Schema and model versions are both `1`; unsupported versions and out-of-range or non-finite values are rejected. The documented model computes `accuracy_component = accuracy^5`, `difficulty_component = difficulty² × length_bonus`, `miss_multiplier = 0.98^misses`, and `combo_multiplier = 1 − 0.10 × (1 − max_combo/object_count)`. Total is the product of these factors and the difficulty component. Values use round-half-away-from-zero to six decimal places by default. Inputs are intentionally transparent and are not calibrated to proprietary datasets.

Profile aggregation sorts by descending performance then ascending id, applies a fixed 0.95 geometric weight by rank, rounds each weighted value and the sum to configured precision, and exposes the ordered entries and values. Fixtures cover a perfect score, a partial score, and rejected over-100% accuracy.

The benchmark builds fixed sparse, dense, and burst-heavy charts, reports their ratings, and includes wall-clock elapsed time. Ratings and workload sizes are deterministic. Benchmark timings naturally vary by host and load.

## Score examples

The `score-perfect.json`, `score-partial.json`, `score-higher-accuracy.json`, and `score-invalid.json` fixtures use a hand-authored four-note chart. They are synthetic examples, not derived from player data. Accuracy is represented as a fraction in `[0, 1]`; `judged` must equal the chart object count, and misses and maximum combo cannot exceed it. The partial example has one miss, 87.5% accuracy, and a two-note maximum combo; the higher-accuracy fixture keeps the same chart, miss count, and combo at 95% accuracy. The invalid example deliberately exceeds both the miss-count and accuracy bounds and must be rejected.

Run the examples with:

```sh
cargo run -q -p mania-performance -- analyze crates/mania-performance/fixtures/score-perfect.json
cargo run -q -p mania-performance -- analyze crates/mania-performance/fixtures/score-partial.json
cargo run -q -p mania-performance -- analyze crates/mania-performance/fixtures/score-higher-accuracy.json
cargo run -q -p mania-performance -- analyze crates/mania-performance/fixtures/score-invalid.json
```

For a valid score, the JSON output exposes the base rating and each multiplier separately. Under the same chart and model configuration, increasing accuracy while holding misses and combo constant cannot lower the accuracy multiplier or total rating. The formula and defaults are experimental, explicitly versioned assumptions; they are not an official rating and are not calibrated against proprietary datasets.
