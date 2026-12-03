# Mania difficulty rating

This crate rates canonical mania events or a parsed `mania_parser::Chart`. The lane-strain model validates lanes, event ranges, timing points, and same-lane overlaps before scoring. It uses no dataset or learned parameters.

The strain model accumulates four explicit features per section. Lane density combines a capped inverse same-lane interval with exponentially decayed prior lane strain. Hand transitions compare hand groups across distinct timestamps, so simultaneous notes do not create transitions within a chord. Chord load is `(simultaneous note count - 1) / key count` per note. Hold occupancy is hold duration divided by the configured decay interval.

Each section divides its summed features by the square root of its event count. The configured power mean aggregates each feature across sections, and normalized feature weights produce the star estimate. The JSON report includes the full configuration, event explanations, section features, peak section, feature ratings, and additive star-rating contributions.

The CLI keeps the calibrated feature report as its default mode. Use the strain model with the default config or a JSON config file:

```sh
cargo run -p mania-difficulty-rating -- chart.json --strain
cargo run -p mania-difficulty-rating -- chart.json --strain --strain-config crates/mania-difficulty-rating/fixtures/strain-config.json
```

Canonical chart JSON follows the schema accepted by `mania-chart-canonicalizer`. The library API also provides `rate_parsed_chart` for `mania_parser::Chart` values.
