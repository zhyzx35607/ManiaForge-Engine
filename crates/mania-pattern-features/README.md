# mania-pattern-features

Deterministic windowed feature extraction for osu!mania charts. The library accepts parsed charts or ordered `NoteEvent` values. Feature windows report source-event ranges, time offsets, per-lane note density, chord sizes, hand changes, inter-onset intervals, jack runs, burst boundaries, holds, mines, and notes that overlap active holds on another lane.

The CLI reads an `.osu` file or JSON chart from a path, or reads either format from standard input. Its optional second argument is a JSON `ExtractionConfig`, for example `'{"lane_count":4,"window_ms":1000,"overlap_percent":50}'`. JSON charts use `keys` and `hit_objects` with `time`, `column`, optional `end_time`, and optional `kind` values `tap`, `hold`, or `mine`. Output is one stable JSON report.

Generate controlled osu!mania fixtures with `cargo run -p mania-pattern-features --bin mania-pattern-fixtures -- /path/to/output 10000 100000 500000`. Run release throughput measurements with `cargo bench -p mania-pattern-features --bench throughput`.
