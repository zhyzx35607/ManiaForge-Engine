# mania-convert

`mania-convert` provides a typed interchange boundary between osu!mania `.osu`
text and the ManiaForge chart model (`version`, key count, supported metadata,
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
The CLI emits JSON for `parse`, `normalize`, and `round-trip-diff`. The
`convert INPUT --to json` operation emits the normalized canonical chart JSON
(`version`, `keys`, `metadata`, `timing_points`, `hit_objects`, and
`provenance`) to stdout or `--output FILE`. Normalized output has an empty
provenance array. Use `--report FILE` to write the JSON conversion report,
including diagnostics and source provenance. Without `--report`, the report is
written to stderr. `--strict` rejects conversions with warning or error
diagnostics.

```text
cargo run -p mania-convert -- parse chart.osu
cargo run -p mania-convert -- normalize chart.osu --output normalized.json
cargo run -p mania-convert -- round-trip-diff chart.osu
cargo run -p mania-convert -- convert chart.osu --to json --report losses.json
```

The supported osu!mania input subset is `Mode: 3` with 1–18 keys, metadata,
timing points, and taps or holds. Unrepresented sections, attributes, and
objects are reported as diagnostics. The JSON output contains the canonical
chart; the optional report retains conversion diagnostics and provenance.
