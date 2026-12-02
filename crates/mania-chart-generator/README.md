# mania-chart-generator

Generates deterministic osu!mania charts from a versioned JSON generation request. The specification defines key count, BPM, duration, subdivision grid, per-beat density bounds, maximum chord size, and motifs. Each motif contains subdivision ticks and chord sizes. The CLI reads a request file or standard input and writes canonical pretty-printed JSON containing the chart and generation summary.

```sh
cargo run -p mania-chart-generator -- crates/mania-chart-generator/fixtures/spec.json
```
