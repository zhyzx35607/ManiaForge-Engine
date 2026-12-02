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
The parser's canonical chart stays unchanged. For pause-aware analysis, wrap it in
an input object with optional `density` and `pause_events` fields:

```json
{
  "chart": {
    "version": 14,
    "keys": 4,
    "metadata": {},
    "timing_points": [{"time": 0, "beat_length": 500, "uninherited": true}],
    "hit_objects": [],
    "warnings": []
  },
  "density": {"window_ms": 1000, "step_ms": 250},
  "pause_events": [{"time_ms": 1200, "duration_ms": 500}]
}
```

Each pause has integer chart-time `time_ms` and positive integer `duration_ms`.
At most 100,000 pauses are accepted; each pause and the span of merged overlapping
pauses is limited to 24 hours, and its end time must fit in a signed 64-bit value.
Overlapping and touching pauses are merged. Scroll does not advance during a pause;
`time_to_scroll` is constant through it. Since inverse mapping is not unique on
that plateau, `scroll_to_time` returns its earliest time. Effective object travel
time remains scroll distance divided by onset velocity, with pause overlap added
as stopped time; scroll distance excludes pauses.
An object intersecting a pause receives `object-spans-pause`; a visual section
crossing a pause start or end sets `crosses_scroll_change`. Omitting
`pause_events` preserves the no-pause behavior.

The benchmark builds the same deterministic synthetic workload for a given note
count on every run. Its elapsed time and throughput fields naturally depend on the
host running the command.
