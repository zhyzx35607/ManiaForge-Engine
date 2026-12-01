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
The CLI emits JSON for `parse`, `normalize`, and `round-trip-diff`; `convert`
emits the requested format and writes the JSON conversion report to stderr or
`--report FILE`.

```text
cargo run -p mania-convert -- parse chart.osu
cargo run -p mania-convert -- normalize chart.osu --output normalized.json
cargo run -p mania-convert -- round-trip-diff chart.osu
cargo run -p mania-convert -- convert chart.osu --to json --report losses.json
```
