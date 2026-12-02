# mania-performance-rating

This crate calculates a local replay-derived performance estimate from canonical chart difficulty attributes and replay judgment counts. It does not use proprietary datasets or game services.

Profile version 1 computes weighted accuracy as the sum of each judgment count times its configured weight, divided by object count times the highest judgment weight. The accuracy component is that fraction raised to `accuracy_exponent`. Difficulty is `star_rating ^ difficulty_exponent * ln(1 + object_count / object_scale)`. The final score multiplies those components by every modifier factor. Density, chord, and jack are preserved in the report as source attributes; the formula intentionally uses the canonical star rating as the difficulty scalar. Modifier types are explicit and currently share a multiplicative effect; their type is retained for explainability and future formula versions.

All chart attributes must be finite and nonnegative, object count must be positive, every chart object must have exactly one judgment, and profile and modifier ranges are validated. Unknown profile versions are rejected. Reports identify the algorithm and profile version and include weighted point totals, component calculations, modifier contributions, aggregation formula, and diagnostics.

Run `cargo run -p mania-performance-rating -- --synthetic` for a deterministic example or pass a JSON `ScoreInput` file. Validate with `cargo test -p mania-performance-rating`, `cargo fmt --check --all`, and `cargo clippy -p mania-performance-rating --all-targets -- -D warnings`.
