# mania-chart-generator

Generates deterministic osu!mania charts from versioned JSON requests. Motif-based generation remains available through the `GenerationRequest` API. The evidence-driven API accepts onset strengths and timestamps, tempo confidence, chart timing bounds, lane count, grid resolution, minimum lane spacing, density cap, and optional hold probability/duration. Output includes a per-event link to its source onset and counts for rejected candidates.

```sh
cargo run -p mania-chart-generator -- crates/mania-chart-generator/fixtures/spec.json
cargo run -p mania-chart-generator -- crates/mania-chart-generator/fixtures/onsets.json > /tmp/candidates.json
```

The evidence-driven API accepts an optional per-beat density envelope and chord probability in addition to its hold probability and duration. Accepted holds reserve their lane until the hold ends. Output includes event provenance, per-category rejections, and candidate, accepted, hold, chord, and serialized-chart byte counts. The CLI reports elapsed time and event throughput on stderr. With the same request and seed, stdout is byte-identical. Timing on stderr is expected to vary between runs.

Run the seeded fixture twice and compare the generated artifacts with:

```sh
cargo run -p mania-chart-generator -- crates/mania-chart-generator/fixtures/onsets.json > /tmp/first.json
cargo run -p mania-chart-generator -- crates/mania-chart-generator/fixtures/onsets.json > /tmp/second.json
cmp /tmp/first.json /tmp/second.json
```
