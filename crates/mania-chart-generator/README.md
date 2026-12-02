# mania-chart-generator

Generates deterministic osu!mania charts from versioned JSON requests. Motif-based generation remains available through the `GenerationRequest` API. The evidence-driven API accepts onset strengths and timestamps, tempo confidence, chart timing bounds, lane count, grid resolution, minimum lane spacing, density cap, and optional hold probability/duration. Output includes a per-event link to its source onset and counts for rejected candidates.

```sh
cargo run -p mania-chart-generator -- crates/mania-chart-generator/fixtures/spec.json
cargo run -p mania-chart-generator -- crates/mania-chart-generator/fixtures/onsets.json > /tmp/candidates.json
```

The evidence-driven CLI writes versioned candidate JSON to stdout and reports elapsed generation time and aggregate constraint rejections to stderr. Re-running with the same request and seed produces byte-identical JSON output.
