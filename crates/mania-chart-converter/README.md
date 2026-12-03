# mania-chart-converter

`mania-chart-converter` converts osu!mania `.osu`, StepMania `.sm` dance-single, and the versioned `maniaforge-chart-json` interchange format. It exposes typed osu and StepMania source models, a canonical chart model, and a typed JSON target model. The conversion report uses `report_version: 1` and records source format, target format, field-level losses, unsupported events, and normalization decisions.

The `.osu` adapter accepts `Mode: 3`, 1–18 keys, metadata, timing points, taps, and holds. It preserves timing-point time, beat length, and inherited status. Timing attributes outside those fields and object types beyond taps and holds are reported as losses. Input is capped at 16 MiB, lines at 64 KiB, events at one million, and parser diagnostics at one thousand.

The `.sm` adapter reads title, artist, BPM changes, and the first `dance-single` note chart. A dance-single chart always maps to four lanes. Its numeric meter is a difficulty rating, so the canonical model reports that field as lost. Additional note charts and unsupported chart styles produce error diagnostics. Taps and hold heads and tails are mapped from note rows. Export writes sixteen sixteenth-note rows per 4/4 measure, and reports timing changes, unsupported metadata, row quantization, and event collisions. Input lines are capped at 64 KiB and note rows at one million.

The JSON target has schema version 1 and stores the osu file version, key count, supported metadata, timing points, taps and holds, lane geometry, and optional ordered extensions. Unknown top-level fields are rejected. All adapters use deterministic ordering for normalized output.

The CLI supports format detection, validation, parsing, normalization, summaries, round-trip comparison, and conversion. A conversion report is written to stderr by default. Use `--report FILE` to write it separately. `--strict` rejects warning and error diagnostics while still emitting the structured report.

```text
cargo run -p mania-chart-converter -- detect chart.osu
cargo run -p mania-chart-converter -- validate chart.sm
cargo run -p mania-chart-converter -- normalize chart.osu --output normalized.json
cargo run -p mania-chart-converter -- round-trip-diff chart.osu
cargo run -p mania-chart-converter -- convert chart.sm --to osu --report losses.json
```
