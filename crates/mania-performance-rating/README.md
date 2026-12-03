# mania-performance-rating

This crate calculates a deterministic Mania performance estimate from chart difficulty attributes and judgment counts. It uses no proprietary datasets or game services. Difficulty components and score-dependent accuracy curves are profile inputs so synthetic fixtures can calibrate the model.

Profile version 3 combines star rating with weighted density, chord, jack, and named skill components. The difficulty value applies the configured exponent and object-count factor. Judgment weights produce a normalized score fraction, which is mapped through a version 1 piecewise-linear accuracy curve. Score, accuracy, and difficulty modifiers are reported separately. Derived report values use the profile's configured decimal rounding with ties rounded away from zero. Input and calibration parameters remain at their configured precision.

Chart attributes and judgment counts are validated against chart size and supported numeric ranges. Profiles validate skill names and weights, curve versions and knot ordering, and rounding precision. Reports include the score inputs, skill contributions, curve result, modifier factors, aggregation formula, and rounding mode.

Score the checked-in synthetic fixture with `cargo run -p mania-performance-rating --offline -- score crates/mania-performance-rating/fixtures/synthetic.json`. Passing an input path directly remains supported. The `--synthetic` shortcut scores the same checked-in fixture.

Sweep normalized accuracy with `cargo run -p mania-performance-rating --offline -- sweep INPUT.json --parameter accuracy --start 0 --end 1 --step 0.05`. Difficulty attributes can be swept with `star-rating`, `density`, `chord`, `jack`, and `skill-component:NAME`. A named skill component must have a corresponding `skill_weights` entry in the profile. Calibration weights can be swept with `density-weight`, `chord-weight`, `jack-weight`, or `skill-weight:NAME`. The earlier positional sweep form remains available and sweeps star rating.

The fixtures include perfect and all-miss boundary scores plus an impossible judgment-count input for validation checks.
