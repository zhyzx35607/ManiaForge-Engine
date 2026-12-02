//! Deterministic replay-derived Mania score estimate with explicit formula versioning.
use serde::{Deserialize, Serialize};
use std::fmt;

pub const PROFILE_VERSION: u32 = 2;

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct ScoreInput {
    pub schema_version: u32,
    pub chart: ChartDifficulty,
    pub replay: ReplayJudgements,
    #[serde(default)]
    pub profile: ScoreProfile,
    #[serde(default)]
    pub modifiers: Vec<Modifier>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct ChartDifficulty {
    pub object_count: u64,
    pub star_rating: f64,
    pub density: f64,
    pub chord: f64,
    pub jack: f64,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize)]
pub struct ReplayJudgements {
    pub marvelous: u64,
    pub perfect: u64,
    pub great: u64,
    pub good: u64,
    pub ok: u64,
    pub miss: u64,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(tag = "type", content = "value", rename_all = "snake_case")]
pub enum Modifier {
    ScoreMultiplier(f64),
    DifficultyMultiplier(f64),
    AccuracyMultiplier(f64),
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(default)]
pub struct ScoreProfile {
    pub version: u32,
    pub name: String,
    pub judgment_weights: [f64; 6],
    pub difficulty_exponent: f64,
    pub accuracy_exponent: f64,
    pub object_scale: f64,
    pub density_weight: f64,
    pub chord_weight: f64,
    pub jack_weight: f64,
    pub accuracy_curve: AccuracyCurve,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(default)]
pub struct AccuracyCurve {
    /// Below this accuracy, performance is reduced by a power curve.
    pub floor: f64,
    /// Controls how quickly accuracy approaches full value above the floor.
    pub exponent: f64,
}

impl Default for AccuracyCurve {
    fn default() -> Self {
        Self {
            floor: 0.0,
            exponent: 2.0,
        }
    }
}

impl Default for ScoreProfile {
    fn default() -> Self {
        Self {
            version: PROFILE_VERSION,
            name: "maniaforge-replay-v2".into(),
            judgment_weights: [1.0, 0.95, 0.8, 0.5, 0.2, 0.0],
            difficulty_exponent: 2.0,
            accuracy_exponent: 2.0,
            object_scale: 100.0,
            density_weight: 0.0,
            chord_weight: 0.0,
            jack_weight: 0.0,
            accuracy_curve: AccuracyCurve::default(),
        }
    }
}

#[derive(Clone, Debug, Serialize)]
pub struct ScoreReport {
    pub schema_version: u32,
    pub algorithm: &'static str,
    pub profile_name: String,
    pub profile_version: u32,
    pub object_count: u64,
    pub accuracy: AccuracyComponent,
    pub difficulty: DifficultyComponent,
    pub aggregation: Aggregation,
    pub diagnostics: Vec<String>,
}

#[derive(Clone, Debug, Serialize)]
pub struct AccuracyComponent {
    pub judgment_counts: ReplayJudgements,
    pub weighted_points: f64,
    pub maximum_points: f64,
    pub fraction: f64,
    pub exponent: f64,
    pub value: f64,
}

#[derive(Clone, Debug, Serialize)]
pub struct DifficultyComponent {
    pub star_rating: f64,
    pub density: f64,
    pub chord: f64,
    pub jack: f64,
    pub exponent: f64,
    pub object_factor: f64,
    pub value: f64,
    pub component_weights: [f64; 3],
}

#[derive(Clone, Debug, Serialize)]
pub struct Aggregation {
    pub modifiers: Vec<ModifierContribution>,
    pub modifier_product: f64,
    pub formula: &'static str,
    pub total: f64,
}

#[derive(Clone, Debug, Serialize)]
pub struct ModifierContribution {
    pub modifier: Modifier,
    pub factor: f64,
}

impl ScoreInput {
    pub fn calculate(&self) -> Result<ScoreReport, InputError> {
        let mut errors = Vec::new();
        if self.schema_version != 1 {
            errors.push("unsupported_schema: schema_version must be 1".to_string());
        }
        let c = &self.chart;
        if c.object_count == 0
            || [c.star_rating, c.density, c.chord, c.jack]
                .iter()
                .any(|v| !v.is_finite() || *v < 0.0)
        {
            errors.push("invalid_chart: object_count must be positive and difficulty attributes finite and nonnegative".into());
        }
        let p = &self.profile;
        if p.version != PROFILE_VERSION
            || p.name.trim().is_empty()
            || p.judgment_weights[0] <= 0.0
            || p.judgment_weights
                .iter()
                .any(|v| !v.is_finite() || !(0.0..=1.0).contains(v))
            || p.judgment_weights.iter().all(|v| *v == 0.0)
            || !p.difficulty_exponent.is_finite()
            || !(0.0..=8.0).contains(&p.difficulty_exponent)
            || !p.accuracy_exponent.is_finite()
            || !(0.0..=16.0).contains(&p.accuracy_exponent)
            || !p.object_scale.is_finite()
            || p.object_scale <= 0.0
            || [p.density_weight, p.chord_weight, p.jack_weight]
                .iter()
                .any(|v| !v.is_finite() || *v < 0.0)
            || !p.accuracy_curve.floor.is_finite()
            || !(0.0..1.0).contains(&p.accuracy_curve.floor)
            || !p.accuracy_curve.exponent.is_finite()
            || !(0.0..=16.0).contains(&p.accuracy_curve.exponent)
        {
            errors.push(
                "invalid_profile: unsupported version or profile values outside supported ranges"
                    .into(),
            );
        }
        let r = self.replay;
        let counts = [r.marvelous, r.perfect, r.great, r.good, r.ok, r.miss];
        let judged = counts.iter().try_fold(0_u64, |sum, n| sum.checked_add(*n));
        if judged != Some(c.object_count) {
            errors.push("judgment_count_mismatch: replay judgments must account for every chart object exactly once".into());
        }
        let mut modifier_product = 1.0;
        let mut modifiers = Vec::with_capacity(self.modifiers.len());
        for modifier in &self.modifiers {
            let factor = match modifier {
                Modifier::ScoreMultiplier(v)
                | Modifier::DifficultyMultiplier(v)
                | Modifier::AccuracyMultiplier(v) => *v,
            };
            if !factor.is_finite() || !(0.0..=10.0).contains(&factor) {
                errors.push(
                    "invalid_modifier: modifier factors must be finite fractions from 0 to 10"
                        .into(),
                );
            }
            modifier_product *= factor;
            modifiers.push(ModifierContribution {
                modifier: modifier.clone(),
                factor,
            });
        }
        if !modifier_product.is_finite() {
            errors.push("invalid_modifier: combined modifier product exceeds numeric range".into());
        }
        if !errors.is_empty() {
            return Err(InputError(errors));
        }

        let total_judged = c.object_count as f64;
        let weighted_points = counts
            .iter()
            .zip(p.judgment_weights)
            .map(|(n, w)| *n as f64 * w)
            .sum::<f64>();
        let maximum_points = total_judged * p.judgment_weights[0];
        let fraction = weighted_points / maximum_points;
        let curve_position =
            ((fraction - p.accuracy_curve.floor) / (1.0 - p.accuracy_curve.floor)).clamp(0.0, 1.0);
        let accuracy_value =
            curve_position.powf(p.accuracy_curve.exponent) * fraction.powf(p.accuracy_exponent);
        let object_factor = (1.0 + total_judged / p.object_scale).ln();
        let skill = c.star_rating
            + p.density_weight * c.density
            + p.chord_weight * c.chord
            + p.jack_weight * c.jack;
        let difficulty_value = skill.powf(p.difficulty_exponent) * object_factor;
        let total = accuracy_value * difficulty_value * modifier_product;
        if ![
            weighted_points,
            maximum_points,
            accuracy_value,
            object_factor,
            difficulty_value,
            total,
        ]
        .iter()
        .all(|v| v.is_finite())
        {
            return Err(InputError(vec![
                "numeric_overflow: score calculation exceeded supported numeric range".into(),
            ]));
        }
        Ok(ScoreReport {
            schema_version: 1,
            algorithm: "maniaforge-replay-score-v1",
            profile_name: p.name.clone(),
            profile_version: p.version,
            object_count: c.object_count,
            accuracy: AccuracyComponent {
                judgment_counts: r,
                weighted_points,
                maximum_points,
                fraction,
                exponent: p.accuracy_exponent,
                value: accuracy_value,
            },
            difficulty: DifficultyComponent {
                star_rating: c.star_rating,
                density: c.density,
                chord: c.chord,
                jack: c.jack,
                exponent: p.difficulty_exponent,
                object_factor,
                value: difficulty_value,
                component_weights: [p.density_weight, p.chord_weight, p.jack_weight],
            },
            aggregation: Aggregation {
                modifiers,
                modifier_product,
                formula: "accuracy.value * difficulty.value * product(modifiers)",
                total,
            },
            diagnostics: Vec::new(),
        })
    }
}

#[derive(Debug)]
pub struct InputError(pub Vec<String>);
impl fmt::Display for InputError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0.join("; "))
    }
}
impl std::error::Error for InputError {}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> ScoreInput {
        ScoreInput {
            schema_version: 1,
            chart: ChartDifficulty {
                object_count: 4,
                star_rating: 2.0,
                density: 1.0,
                chord: 0.5,
                jack: 0.25,
            },
            replay: ReplayJudgements {
                marvelous: 2,
                perfect: 1,
                great: 1,
                ..Default::default()
            },
            profile: ScoreProfile::default(),
            modifiers: vec![],
        }
    }

    #[test]
    fn known_answer_and_modifier_attribution_are_reproducible() {
        let base = sample().calculate().unwrap();
        assert!((base.accuracy.fraction - 0.9375).abs() < 1e-12);
        assert!((base.difficulty.value - 4.0 * 1.04_f64.ln()).abs() < 1e-12);
        let accuracy_curve_position =
            0.9375_f64 / (1.0 - ScoreProfile::default().accuracy_curve.floor);
        let expected_accuracy = accuracy_curve_position
            .powf(ScoreProfile::default().accuracy_curve.exponent)
            * 0.9375_f64.powi(2);
        assert!((base.aggregation.total - expected_accuracy * 4.0 * 1.04_f64.ln()).abs() < 1e-12);
        let mut modified = sample();
        modified.modifiers.push(Modifier::ScoreMultiplier(0.5));
        let report = modified.calculate().unwrap();
        assert!((report.aggregation.total * 2.0 - base.aggregation.total).abs() < 1e-12);
        assert_eq!(report.aggregation.modifiers.len(), 1);
    }

    #[test]
    fn rejects_missing_judgements_and_unknown_profiles() {
        let mut input = sample();
        input.replay.miss = 1;
        assert!(input.calculate().unwrap_err().0[0].starts_with("judgment_count_mismatch"));
        input.replay.miss = 0;
        input.profile.version = 3;
        assert!(input
            .calculate()
            .unwrap_err()
            .0
            .iter()
            .any(|e| e.starts_with("invalid_profile")));
    }
}
