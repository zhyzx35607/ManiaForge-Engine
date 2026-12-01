# ManiaForge performance points

`mania-pp engine INPUT.json` emits deterministic component attribution for a
local Mania performance estimate. The engine does not use proprietary data or
hidden calibration inputs. Results identify algorithm `maniaforge-performance-v1`
and ruleset version 1. Unknown schema or ruleset versions are rejected.

The chart can contain raw `keys` and `events` (`mania_parser::HitObject`
objects), which are analyzed with `mania-difficulty` lane strain, or derived
`object_count`, `long_note_count`, `density`, `chord`, and `jack` features.
Replay summaries supply fractional `accuracy`, `misses`, and `max_combo`.
Ruleset parameters can override `accuracy_exponent`, `miss_penalty_per_miss`,
`combo_penalty`, the three `skill_weights`, and `object_scale`.

For feature inputs, combined difficulty is the weighted mean of density, chord,
and jack. For raw events, the configured weights are applied to the
`mania-difficulty` analysis. Base PP is combined difficulty squared, multiplied
by the square root of the long-note factor and `ln(1 + object_count /
object_scale)`. Accuracy, per-miss, and combo multipliers are then applied.
The JSON result reports all these values separately.

An empty event chart with a valid key count returns zero PP. Invalid key counts,
negative event times, invalid lanes, reversed or zero-duration holds, non-finite
features, and inconsistent replay bounds return diagnostics. Event ordering is
stable and follows the difficulty analyzer's `(time, original index)` ordering.

Run the crate checks with `cargo test -p mania-pp` and
`cargo clippy -p mania-pp --all-targets -- -D warnings`.
