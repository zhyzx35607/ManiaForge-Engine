# mania-chart-generator

Generates deterministic osu!mania charts from versioned JSON requests. Motif-based generation remains available through the `GenerationRequest` API. The evidence-driven API accepts onset strengths and timestamps, tempo confidence, chart timing bounds, lane count, grid resolution, minimum lane spacing, density cap, and optional hold probability/duration. Output includes a per-event link to its source onset and counts for rejected candidates.

The `generate` CLI command also accepts the motif generator's core settings directly. It requires a seed, key count, BPM, and duration; density, grid, chord, lane, hand, and hold constraints can be set with flags. By default it considers each grid tick with chord sizes up to the configured maximum. Repeat `--motif-step TICK:CHORD_SIZE` to provide a custom motif. Successful requests write a JSON result to stdout and a short run summary to stderr. Constraint failures write a JSON diagnostic with an actionable message to stdout and exit with status 2.

Motif requests define a synthetic beat grid directly through BPM, subdivisions, duration, density bounds, and pattern constraints. They require no onset dataset. Successful requests emit a machine-readable chart and summary. Invalid or infeasible generation requests emit a JSON `diagnostic` object on stdout and exit with status 2.

When `target_density` is zero, `difficulty.level` selects a linear target between the configured per-beat density minimum and maximum. A positive `target_density` sets the target directly. Scheduling quantizes every event to the configured subdivision grid, reserves occupied lanes through hold ends, and rejects a chart when its motifs cannot satisfy the requested target under the lane and pattern limits. Generated events are serialized and parsed through `mania-parser` before the API returns. Reports include the realized and target density, classifier-labeled pattern sections with supporting feature names, and any constraint deviations.

```sh
cargo run -p mania-chart-generator -- generate --seed 8128 --key-count 4 --bpm 120 --duration-beats 4 --density-min 1 --density-max 3
cargo run -p mania-chart-generator -- generate --seed 8128 --key-count 4 --bpm 120 --duration-beats 4 --max-chord-size 2 --motif-step 0:1 --motif-step 2:2
cargo run -p mania-chart-generator -- crates/mania-chart-generator/fixtures/spec.json
cargo run -p mania-chart-generator -- crates/mania-chart-generator/fixtures/onsets.json > /tmp/candidates.json
cargo run -p mania-chart-generator -- crates/mania-chart-generator/fixtures/infeasible.json
```

Run `cargo run -p mania-chart-generator -- generate --help` to see all direct generation flags. The JSON request interface remains available for full motif specifications and evidence-driven onset requests.

The evidence-driven API accepts an optional per-beat density cap and target envelope, a global per-beat target, chord probability, repeated-lane run limit, hand-transition limit, and optional left/right balance tolerance. Accepted holds reserve their lane until the hold ends. Seeded lane assignment balances lane use and projected hand load. Output includes onset provenance (including chord lanes), classifier-backed pattern sections, hard-constraint violations, left/right totals, per-category rejections, and candidate, accepted, hold, chord, and serialized-chart byte counts. The CLI reports elapsed time and event throughput on stderr. With the same request and seed, stdout is byte-identical. Timing on stderr is expected to vary between runs.

Run the seeded fixture twice and compare the generated artifacts with:

```sh
cargo run -p mania-chart-generator -- crates/mania-chart-generator/fixtures/onsets.json > /tmp/first.json
cargo run -p mania-chart-generator -- crates/mania-chart-generator/fixtures/onsets.json > /tmp/second.json
cmp /tmp/first.json /tmp/second.json
```
