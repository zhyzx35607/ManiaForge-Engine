# mania-performance

`mania-performance` analyzes parsed osu!mania charts using the deterministic `maniaforge-lane-strain-v1` model. The chart's key count controls lane validation, notes at identical timestamps are treated as simultaneous chords, and uninherited timing points produce right-continuous tempo segments that scale note density. Inherited scroll-velocity points do not alter difficulty timing.

Each section reports normalized density, chord, hand movement, jack, and hold contributions. Overall difficulty is the Euclidean norm of the weighted section-peak components. The optional `maniaforge-experimental-performance-v1` score applies accuracy, miss, and combo multipliers to a chart-length-scaled squared difficulty value. It is experimental and is not an official osu! rating.

Input JSON has `schema_version: 1`, a parsed `chart`, optional `config`, optional `hit_statistics`, and optional `performance_config`. A supplied `config.keys` must match the chart key count. Hit statistics must judge exactly the chart's object count.

```sh
cargo run -p mania-performance -- analyze crates/mania-performance/fixtures/timing-change.json
cargo run -p mania-performance -- benchmark
cargo bench -p mania-performance --bench chart_profiles
```

The benchmark builds fixed sparse, dense, and burst-heavy charts, reports their ratings, and includes wall-clock elapsed time. Ratings and workload sizes are deterministic. Benchmark timings naturally vary by host and load.
