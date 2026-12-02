# mania-scroll-analysis

This crate maps timing points and inherited osu!mania velocity changes to piecewise
scroll regions, calculates per-object scroll travel, and reports configurable
half-open note-density windows. It accepts the parser's JSON `Chart` representation
or a wrapper containing `chart` and optional `density` fields.

```sh
cargo run -p mania-scroll-analysis -- crates/mania-scroll-analysis/fixtures/synthetic.json
cargo run -p mania-scroll-analysis -- --fixture
cargo run -p mania-scroll-analysis -- --benchmark 100000
```

Analysis JSON carries `schema_version: 1`. Density defaults to a 1,000 ms window
advanced in 250 ms steps. Timestamps are normalized to integer microseconds before
timing-event sorting. Equal-time points retain input order, with the final tempo
and inherited multiplier at that timestamp applying to the following region.

Analysis also emits window-aligned `sections` with integrated visual distance,
average velocity, note count, object-index evidence, and a flag when a scroll
region boundary falls inside the section. Inputs are bounded to 100,000 timing
points, 1,000,000 hit objects, 100,000 density windows, and 16 MiB of JSON.
The canonical parser chart has no pause-event field, so these results model the
scroll motion implied by timing points and inherited velocity changes only.

The benchmark builds the same deterministic synthetic workload for a given note
count on every run. Its elapsed time and throughput fields naturally depend on the
host running the command.
