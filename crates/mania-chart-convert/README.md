# mania-chart-convert

`mania-chart-convert` provides a typed interchange boundary between osu!mania `.osu`,
StepMania `.sm` dance-single charts, and the ManiaForge chart model (`version`, key count, supported metadata,
timing points, and tap/hold objects). osu!mania `Mode: 3` and `CircleSize`
from 1 through 18 are required. Hit-object `x` is mapped to a zero-based lane
using the osu!mania lane intervals; taps and holds (including hold end times)
are represented. Timing-point time, beat length, and inherited/uninherited
status are represented. Events, other object types, and timing-point attributes
outside those three values are not preserved and are returned as diagnostics.
Malformed records recovered by the underlying parser are also reported.

The library exposes `import`, `export`, `convert`, `normalize`, and
`round_trip_diff`. Normalization orders timing points by timestamp (uninherited
first at ties) and objects by timestamp, lane, end time, then object type.
The diagnostic envelope declares `report_version: 1`; this version evolves
independently from the osu file version stored in the chart.
The bounded `.sm` adapter supports title, artist, one dance-single note chart, BPM tags,
and four lane taps and holds. Unsupported tags, note events, chart styles, and BPM changes
are surfaced as source-line loss diagnostics. Its text parser caps individual lines at 64 KiB
and note rows at one million. The CLI emits JSON for `parse`, `normalize`, `summary`, and `round-trip-diff`. The
`convert INPUT --to json` operation emits the normalized canonical chart JSON
(`version`, `keys`, `lane_geometry`, `metadata`, `timing_points`, `hit_objects`, and
`provenance`) to stdout or `--output FILE`. Normalized output has an empty
provenance array. Use `--report FILE` to write the JSON conversion report,
including diagnostics and source provenance. Without `--report`, the report is
written to stderr. `--strict` rejects conversions with warning or error
diagnostics.

```text
cargo run -p mania-chart-convert -- parse chart.osu
cargo run -p mania-chart-convert -- normalize chart.osu --output normalized.json
cargo run -p mania-chart-convert -- summary chart.osu
cargo run -p mania-chart-convert -- round-trip-diff chart.osu
cargo run -p mania-chart-convert -- convert chart.sm --to osu --report losses.json
```

The supported osu!mania input subset is `Mode: 3` with 1–18 keys, metadata,
timing points, and taps or holds. Unrepresented sections, attributes, and
objects are reported as diagnostics. The JSON output contains the canonical
chart; the optional report retains conversion diagnostics and provenance.

## Canonical JSON format

The second interchange format is the independently specified `maniaforge-chart-json` format: one UTF-8 JSON object with `version` (osu file version), `keys` (1–18), `lane_geometry` (`lanes`, `min_x`, and `max_x`; currently osu!'s 0..512 playfield split evenly), `metadata` (`title`, `artist`, `creator`, `version`, `source` strings), `timing_points` (finite `time` and `beat_length` numbers plus `uninherited` boolean), and `hit_objects` (`time`, `end_time` integer milliseconds, zero-based `column`, and `is_hold` boolean). Holds use inclusive start and end timestamps as represented by the osu!mania parser. Provenance and diagnostics belong to the conversion report and do not affect chart semantics.

`round-trip-diff` classifies a cycle as `semantic_equality`, `representational_difference`, or `irrecoverable_loss`. The `equal` field remains as a compatibility convenience. Warning or error diagnostics identify source information outside this canonical subset; diagnostics retain field names and source lines where available.
