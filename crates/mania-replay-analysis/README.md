# mania-replay-analysis

`mania-replay-analysis` compares the workspace's JSON chart representation with
JSON or MFR1 replay events. Generic lane/action records and integer-millisecond
offsets provide replay accuracy without proprietary replay fields.

## Inputs

A chart contains `keys` from 1 through 18 and a time-ordered `objects` array.
Each object contains an integer `time_ms`, a zero-based `column`, and an
optional `end_time_ms`. Supplying `end_time_ms` marks the object as a hold.

A JSON replay contains the same `keys` count and a time-ordered `events` array.
Each event has an integer `time_ms`, a zero-based `column`, and an `action` of
`down` or `up`. Events at equal timestamps retain their input order. Key state
must be balanced, and repeated identical events are rejected. MFR1 uses a
`MFR1` header, a `keys=N` declaration, then `time_ms,column,down|up` lines.

Both JSON inputs are limited to 16 MiB. Replay event count and chart object
count are limited to 1,000,000. Alignment limits each lane to 20,000 objects
and 20,000 press events. Invalid ordering, lanes, holds, and event state are
reported as input errors.

## Analysis

Default inclusive hit windows are Great at 22 ms, Good at 50 ms, and OK at
100 ms. A JSON config can override them and the histogram bin width.

```json
{
  "schema_version": 1,
  "windows": {"great_ms": 18, "good_ms": 45, "ok_ms": 90},
  "histogram_bin_width_ms": 5
}
```

Notes and press events are aligned independently per lane. Each note uses the
nearest remaining press inside the OK window, with equal-distance ties going
to the earlier event. A one-step lookahead keeps an input available when it
is the next note's only candidate. Chart order and replay event order make
simultaneous cases deterministic. The report marks notes with overlapping
eligible notes or presses as ambiguous.

Accuracy weights Great as 1, Good as 2/3, OK as 1/3, and Miss as 0, divided by
the total chart-object count. Misses score zero and their offsets are counted
in `timing_excluded_miss_count`. Timing distribution fields aggregate matched
note-head errors. The report also counts excluded extra presses and hold-tail
samples. Unstable rate is ten times the population standard deviation of
matched head errors. `unstable_rate_ms` is null below two samples.

Hold completion is based on the release paired with its matched press. A
missed hold head reports `hold_completed=false` and `hold_error_ms=null`. Extra
down events are reported separately. An extra press is marked duplicate when
it falls inside the OK window of a matched chart object in the same lane.

## CLI

```text
cargo run -p mania-replay-analysis -- analyze CHART.json REPLAY.json|REPLAY.mfr [CONFIG.json]
cargo run -p mania-replay-analysis -- inspect REPLAY.json
cargo run -p mania-replay-analysis -- fixture perfect|early|late|offset|miss|hold|simultaneous|duplicate-press|reordered-event|malformed SEED OBJECTS
cargo run -p mania-replay-analysis -- analyze-fixture perfect|early|late|offset|miss|hold|simultaneous|duplicate-press|reordered-event|malformed OBJECTS
```

Analysis reports use `schema_version: 1`. Successful commands write
deterministic JSON to standard output. Input failures identify whether the
chart, replay, or config failed. `reordered-event` creates an invalid fixture
for checking replay-order diagnostics.
