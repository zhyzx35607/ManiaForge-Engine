# mania-performance-rating

This crate calculates a local replay-derived performance estimate from canonical chart difficulty attributes and replay judgment counts. It does not use proprietary datasets or game services.

Profile version 2 computes weighted accuracy as the sum of each judgment count times its configured weight, divided by object count times the highest judgment weight. Accuracy is shaped by the configured floor/exponent curve and the profile accuracy exponent. Difficulty is `(star_rating + density_weight*density + chord_weight*chord + jack_weight*jack) ^ difficulty_exponent * ln(1 + object_count / object_scale)`. Defaults preserve zero weights for optional skill components. The report includes the component weights, score components, and modifier contributions.

All chart attributes must be finite and nonnegative, object count must be positive, every chart object must have exactly one judgment, and profile and modifier ranges are validated. Unknown profile versions are rejected. Reports identify the algorithm and profile version and include weighted point totals, component calculations, modifier contributions, aggregation formula, and diagnostics.

Run `cargo run -p mania-performance-rating -- --synthetic` for a deterministic example or pass a JSON `ScoreInput` file. Sweep star difficulty with `cargo run -p mania-performance-rating -- sweep INPUT.json START END STEP`; output contains a full deterministic breakdown at each point.
