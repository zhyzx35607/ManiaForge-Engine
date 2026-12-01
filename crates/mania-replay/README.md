# mania-replay

Deterministic replay alignment and timing analysis. JSON input uses integer absolute millisecond timestamps and zero-based lanes. Chart JSON has `keys` and `objects`, each with `time_ms`, `column`, and optional `end_time_ms` for a hold. Replay JSON has `keys` and `events`, each with `time_ms`, `column`, and `action` (`down` or `up`). Events must be timestamp ordered. Equal-time events retain input order. Every press is assigned once to the nearest eligible chart object in the same lane, with earlier presses winning equal-distance ties. Unmatched chart objects count as misses and unused presses are ignored.

Run `cargo run -p mania-replay -- analyze chart.json replay.json` for versioned JSON analysis, `cargo run -p mania-replay -- fixture 123 100` to generate a reproducible chart/replay pair (`chart` and `replay` JSON members), or `cargo run -p mania-replay -- bench 123` for a synthetic benchmark with a fixed seed. Replay validation checks key state, lanes, and chronological event ordering. Accuracy uses Great=1, Good=2/3, OK=1/3 and Miss=0. Hit-error histograms use signed bins of 10 ms by default. Unstable rate is the population standard deviation of signed hit errors and is `null` when the configured minimum sample count is not met.

Example chart input:

```json
{"keys":2,"objects":[{"time_ms":100,"column":0},{"time_ms":400,"column":1,"end_time_ms":700}]}
```

Example replay input:

```json
{"keys":2,"events":[{"time_ms":102,"column":0,"action":"down"},{"time_ms":250,"column":1,"action":"down"},{"time_ms":710,"column":1,"action":"up"}]}
```
