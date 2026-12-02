# mania-chart-generator

Generates deterministic osu!mania charts from versioned JSON requests. Motif-based generation remains available through the `GenerationRequest` API. The evidence-driven API accepts onset strengths and timestamps, tempo confidence, chart timing bounds, lane count, grid resolution, minimum lane spacing, density cap, and optional hold probability/duration. Output includes a per-event link to its source onset and counts for rejected candidates.

```sh
cargo run -p mania-chart-generator -- crates/mania-chart-generator/fixtures/spec.json
cargo run -p mania-chart-generator -- crates/mania-chart-generator/fixtures/onsets.json > /tmp/candidates.json
```

The evidence-driven API accepts an optional per-beat density cap and target envelope, a global per-beat target, chord probability, repeated-lane run limit, hand-transition limit, and optional left/right balance tolerance. Accepted holds reserve their lane until the hold ends. Seeded lane assignment balances lane use and projected hand load. Output includes onset provenance (including chord lanes), hard-constraint violations, left/right totals, per-category rejections, and candidate, accepted, hold, chord, and serialized-chart byte counts. The CLI reports elapsed time and event throughput on stderr. With the same request and seed, stdout is byte-identical. Timing on stderr is expected to vary between runs.

Run the seeded fixture twice and compare the generated artifacts with:

```sh
cargo run -p mania-chart-generator -- crates/mania-chart-generator/fixtures/onsets.json > /tmp/first.json
cargo run -p mania-chart-generator -- crates/mania-chart-generator/fixtures/onsets.json > /tmp/second.json
cmp /tmp/first.json /tmp/second.json
```
