# Mania strain rating

The crate maps parsed or canonical mania notes to per-window lane density, hand load, burst rate, hold load, and decayed prior-window strain. Its star estimate is the generalized mean (power 1.5) of window strain multiplied by `star_scale`. This is a deterministic comparative estimate, not a calibrated official game rating.

Each report uses schema version 1 and includes the algorithm version, complete config, window bounds, per-lane counts, hand loads, burst contribution, recovery factor, total strain, and contributing lanes. Config fields are validated before use. Canonical CLI input uses the schema accepted by `mania-chart-canonicalizer`.

Run with `cargo run -p mania-strain-rating -- crates/mania-strain-rating/fixtures/sparse.json`.
