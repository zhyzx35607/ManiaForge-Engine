//! Deterministic, explainable local Mania performance-point estimates.
//! This model is not an official game scoring implementation.
use serde::{Deserialize, Serialize};
use std::fmt;

/// Current parameterized performance model schema.
pub const RULESET_SCHEMA_VERSION: u32 = 1;

/// Inputs accepted by the chart-derived performance engine. Event inputs are
/// analyzed by mania-difficulty using its deterministic lane-strain algorithm.
#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct EngineInput {
    pub schema_version: u32,
    #[serde(default)]
    pub ruleset: PerformanceRuleset,
    pub chart: ChartFeaturesInput,
    pub replay: ReplaySummary,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(untagged)]
pub enum ChartFeaturesInput {
    Events {
        keys: u8,
        events: Vec<mania_parser::HitObject>,
    },
    Features {
        object_count: u64,
        long_note_count: u64,
        density: f64,
        chord: f64,
        jack: f64,
    },
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct ReplaySummary {
    pub accuracy: f64,
    pub misses: u64,
    #[serde(default)]
    pub max_combo: u64,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(default)]
pub struct PerformanceRuleset {
    pub version: u32,
    pub profile: String,
    pub accuracy_exponent: f64,
    pub miss_penalty_per_miss: f64,
    pub combo_penalty: f64,
    pub skill_weights: [f64; 3],
    pub object_scale: f64,
}

impl Default for PerformanceRuleset {
    fn default() -> Self {
        Self {
            version: RULESET_SCHEMA_VERSION,
            profile: "maniaforge-configurable-v1".into(),
            accuracy_exponent: 5.0,
            miss_penalty_per_miss: 0.02,
            combo_penalty: 0.1,
            skill_weights: [1.0; 3],
            object_scale: 1500.0,
        }
    }
}

#[derive(Clone, Debug, Serialize)]
pub struct EngineResult {
    pub schema_version: u32,
    pub algorithm: &'static str,
    pub ruleset_version: u32,
    pub ruleset_profile: String,
    pub object_count: u64,
    pub difficulty: ComponentDifficulty,
    pub base_pp: f64,
    pub accuracy: AccuracyScaling,
    pub misses: MissPenalty,
    pub combo_multiplier: f64,
    pub total_pp: f64,
}

#[derive(Clone, Debug, Serialize)]
pub struct ComponentDifficulty {
    pub density: f64,
    pub chord: f64,
    pub jack: f64,
    pub combined: f64,
}
#[derive(Clone, Debug, Serialize)]
pub struct AccuracyScaling {
    pub value: f64,
    pub exponent: f64,
    pub multiplier: f64,
}
#[derive(Clone, Debug, Serialize)]
pub struct MissPenalty {
    pub count: u64,
    pub per_miss: f64,
    pub multiplier: f64,
}

impl EngineInput {
    pub fn calculate(&self) -> Result<EngineResult, InputError> {
        let mut errors = Vec::new();
        if self.schema_version != 1 {
            errors.push(Diagnostic {
                code: "unsupported_schema",
                message: "schema_version must be 1".into(),
            });
        }
        let r = &self.ruleset;
        if r.version != RULESET_SCHEMA_VERSION
            || r.profile.trim().is_empty()
            || !r.accuracy_exponent.is_finite()
            || r.accuracy_exponent <= 0.0
            || !r.miss_penalty_per_miss.is_finite()
            || !(0.0..=1.0).contains(&r.miss_penalty_per_miss)
            || !r.combo_penalty.is_finite()
            || !(0.0..=1.0).contains(&r.combo_penalty)
            || r.skill_weights
                .iter()
                .any(|weight| !weight.is_finite() || *weight < 0.0)
            || r.skill_weights.iter().sum::<f64>() <= 0.0
            || !r.skill_weights.iter().sum::<f64>().is_finite()
            || !r.object_scale.is_finite()
            || r.object_scale <= 0.0
        {
            errors.push(Diagnostic {
                code: "invalid_ruleset",
                message: "ruleset parameters are outside supported ranges".into(),
            });
        }
        let replay = &self.replay;
        if !replay.accuracy.is_finite() || !(0.0..=1.0).contains(&replay.accuracy) {
            errors.push(Diagnostic {
                code: "invalid_accuracy",
                message: "accuracy must be a finite fraction from 0 to 1".into(),
            });
        }
        let attributes = match &self.chart {
            ChartFeaturesInput::Events { keys, events } => {
                let chart = mania_parser::Chart {
                    keys: *keys,
                    hit_objects: events.clone(),
                    ..Default::default()
                };
                let config = mania_difficulty::DifficultyConfig {
                    skill_weights: r.skill_weights,
                    ..Default::default()
                };
                match mania_difficulty::analyze(&chart, &config) {
                    Ok(analysis) => Some((
                        events.len() as u64,
                        events.iter().filter(|event| event.is_hold).count() as u64,
                        analysis.skills.density,
                        analysis.skills.chord,
                        analysis.skills.jack,
                        analysis.star_rating,
                    )),
                    Err(message) => {
                        errors.push(Diagnostic {
                            code: "invalid_chart",
                            message,
                        });
                        None
                    }
                }
            }
            ChartFeaturesInput::Features {
                object_count,
                long_note_count,
                density,
                chord,
                jack,
            } => {
                if *object_count == 0
                    || *long_note_count > *object_count
                    || [density, chord, jack]
                        .iter()
                        .any(|v| !v.is_finite() || **v < 0.0)
                {
                    errors.push(Diagnostic { code: "invalid_chart_features", message: "object_count must be positive, long notes cannot exceed it, and skills must be finite and nonnegative".into() });
                    None
                } else {
                    let skill = (density * r.skill_weights[0]
                        + chord * r.skill_weights[1]
                        + jack * r.skill_weights[2])
                        / r.skill_weights.iter().sum::<f64>();
                    if !skill.is_finite() {
                        errors.push(Diagnostic {
                            code: "invalid_chart_features",
                            message: "weighted difficulty exceeds the supported numeric range"
                                .into(),
                        });
                        None
                    } else {
                        Some((
                            *object_count,
                            *long_note_count,
                            *density,
                            *chord,
                            *jack,
                            skill,
                        ))
                    }
                }
            }
        };
        if let Some((count, _, _, _, _, _)) = attributes {
            if count > 0 && (replay.misses > count || replay.max_combo > count) {
                errors.push(Diagnostic {
                    code: "invalid_replay",
                    message: "misses and max_combo cannot exceed chart object count".into(),
                });
            }
        }
        if !errors.is_empty() {
            return Err(InputError(errors));
        }
        let (count, holds, density, chord, jack, event_star) =
            attributes.expect("validated chart features");
        if count == 0 {
            return Ok(EngineResult {
                schema_version: 1,
                algorithm: "maniaforge-performance-v1",
                ruleset_version: r.version,
                ruleset_profile: r.profile.clone(),
                object_count: 0,
                difficulty: ComponentDifficulty {
                    density,
                    chord,
                    jack,
                    combined: 0.0,
                },
                base_pp: 0.0,
                accuracy: AccuracyScaling {
                    value: replay.accuracy,
                    exponent: r.accuracy_exponent,
                    multiplier: 0.0,
                },
                misses: MissPenalty {
                    count: 0,
                    per_miss: r.miss_penalty_per_miss,
                    multiplier: 1.0,
                },
                combo_multiplier: 0.0,
                total_pp: 0.0,
            });
        }
        let combined = if matches!(self.chart, ChartFeaturesInput::Events { .. }) {
            event_star
        } else {
            (density * r.skill_weights[0] + chord * r.skill_weights[1] + jack * r.skill_weights[2])
                / r.skill_weights.iter().sum::<f64>()
        };
        let base = combined.powi(2)
            * (1.0 + holds as f64 / count as f64).sqrt()
            * (count as f64 / r.object_scale).ln_1p();
        let accuracy_multiplier = replay.accuracy.powf(r.accuracy_exponent);
        let miss_multiplier = (1.0 - r.miss_penalty_per_miss).powf(replay.misses as f64);
        let combo_multiplier =
            (1.0 - r.combo_penalty * (1.0 - replay.max_combo as f64 / count as f64)).max(0.0);
        Ok(EngineResult {
            schema_version: 1,
            algorithm: "maniaforge-performance-v1",
            ruleset_version: r.version,
            ruleset_profile: r.profile.clone(),
            object_count: count,
            difficulty: ComponentDifficulty {
                density,
                chord,
                jack,
                combined,
            },
            base_pp: base,
            accuracy: AccuracyScaling {
                value: replay.accuracy,
                exponent: r.accuracy_exponent,
                multiplier: accuracy_multiplier,
            },
            misses: MissPenalty {
                count: replay.misses,
                per_miss: r.miss_penalty_per_miss,
                multiplier: miss_multiplier,
            },
            combo_multiplier,
            total_pp: base * accuracy_multiplier * miss_multiplier * combo_multiplier,
        })
    }
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct CalculationInput {
    pub schema_version: u32,
    pub difficulty: DifficultyAttributes,
    pub score: Score,
    #[serde(default)]
    pub rules: Ruleset,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct DifficultyAttributes {
    pub star_rating: f64,
    pub object_count: u64,
    pub long_note_count: u64,
    pub density: f64,
    pub chord: f64,
    pub jack: f64,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct Score {
    pub accuracy: f64,
    pub misses: u64,
    pub max_combo: u64,
    pub judgments: Judgments,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize)]
pub struct Judgments {
    pub perfect: u64,
    pub great: u64,
    pub good: u64,
    pub ok: u64,
    pub miss: u64,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(default)]
pub struct Ruleset {
    pub profile: String,
    pub perfect_weight: f64,
    pub great_weight: f64,
    pub good_weight: f64,
    pub ok_weight: f64,
    pub miss_weight: f64,
    pub accuracy_exponent: f64,
    pub miss_penalty: f64,
    pub combo_penalty: f64,
    pub skill_weights: [f64; 3],
}

impl Default for Ruleset {
    fn default() -> Self {
        Self {
            profile: "maniaforge-standard-v1".into(),
            perfect_weight: 1.0,
            great_weight: 0.9,
            good_weight: 0.5,
            ok_weight: 0.2,
            miss_weight: 0.0,
            accuracy_exponent: 5.0,
            miss_penalty: 0.02,
            combo_penalty: 0.1,
            skill_weights: [1.0, 1.0, 1.0],
        }
    }
}

#[derive(Clone, Debug, Serialize)]
pub struct CalculationResult {
    pub schema_version: u32,
    pub algorithm: &'static str,
    pub rules_profile: String,
    pub normalized_accuracy: f64,
    pub base_pp: f64,
    pub accuracy_component: f64,
    pub miss_component: f64,
    pub combo_component: f64,
    pub skill_component: f64,
    pub total_pp: f64,
}

#[derive(Clone, Debug, Serialize)]
pub struct Diagnostic {
    pub code: &'static str,
    pub message: String,
}

#[derive(Debug)]
pub struct InputError(pub Vec<Diagnostic>);
impl fmt::Display for InputError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{}",
            self.0
                .iter()
                .map(|d| d.message.as_str())
                .collect::<Vec<_>>()
                .join("; ")
        )
    }
}
impl std::error::Error for InputError {}

impl CalculationInput {
    pub fn calculate(&self) -> Result<CalculationResult, InputError> {
        let mut errors = Vec::new();
        let mut issue = |code, message: String| errors.push(Diagnostic { code, message });
        if self.schema_version != 1 {
            issue(
                "unsupported_schema",
                format!(
                    "schema_version {} is unsupported; expected 1",
                    self.schema_version
                ),
            );
        }
        let d = &self.difficulty;
        if !d.star_rating.is_finite() || d.star_rating < 0.0 {
            issue(
                "invalid_difficulty",
                "star_rating must be finite and nonnegative".into(),
            );
        }
        for (name, val) in [("density", d.density), ("chord", d.chord), ("jack", d.jack)] {
            if !val.is_finite() || val < 0.0 {
                issue(
                    "invalid_difficulty",
                    format!("{name} must be finite and nonnegative"),
                );
            }
        }
        if d.object_count == 0 || d.long_note_count > d.object_count {
            issue(
                "invalid_difficulty",
                "object_count must be positive and long_note_count cannot exceed it".into(),
            );
        }
        let s = &self.score;
        if !s.accuracy.is_finite() || !(0.0..=1.0).contains(&s.accuracy) {
            issue(
                "invalid_accuracy",
                "accuracy must be a finite fraction from 0 to 1".into(),
            );
        }
        if s.misses > d.object_count || s.max_combo > d.object_count {
            issue(
                "invalid_score",
                "misses and max_combo cannot exceed object_count".into(),
            );
        }
        let judged = s
            .judgments
            .perfect
            .saturating_add(s.judgments.great)
            .saturating_add(s.judgments.good)
            .saturating_add(s.judgments.ok)
            .saturating_add(s.judgments.miss);
        if judged != d.object_count {
            issue(
                "judgment_count_mismatch",
                format!(
                    "judgment counts total {judged}, expected {}",
                    d.object_count
                ),
            );
        }
        if s.judgments.miss != s.misses {
            issue(
                "miss_count_mismatch",
                "misses must equal judgments.miss".into(),
            );
        }
        if judged > 0 {
            let r = &self.rules;
            let expected = (s.judgments.perfect as f64 * r.perfect_weight
                + s.judgments.great as f64 * r.great_weight
                + s.judgments.good as f64 * r.good_weight
                + s.judgments.ok as f64 * r.ok_weight
                + s.judgments.miss as f64 * r.miss_weight)
                / judged as f64;
            if s.accuracy.is_finite() && (s.accuracy - expected).abs() > 1e-6 {
                issue(
                    "accuracy_count_mismatch",
                    format!(
                        "accuracy {:.6} does not match judgment-derived accuracy {:.6}",
                        s.accuracy, expected
                    ),
                );
            }
        }
        let r = &self.rules;
        if r.profile.trim().is_empty()
            || [
                r.perfect_weight,
                r.great_weight,
                r.good_weight,
                r.ok_weight,
                r.miss_weight,
                r.accuracy_exponent,
                r.miss_penalty,
                r.combo_penalty,
            ]
            .iter()
            .any(|v| !v.is_finite())
            || [
                r.perfect_weight,
                r.great_weight,
                r.good_weight,
                r.ok_weight,
                r.miss_weight,
            ]
            .iter()
            .any(|v| !(0.0..=1.0).contains(v))
            || r.accuracy_exponent <= 0.0
            || !(0.0..=1.0).contains(&r.miss_penalty)
            || !(0.0..=1.0).contains(&r.combo_penalty)
            || r.skill_weights.iter().any(|v| !v.is_finite() || *v < 0.0)
            || r.skill_weights.iter().sum::<f64>() <= 0.0
        {
            issue(
                "invalid_ruleset",
                "rules profile, weights, exponents, and penalties are outside supported ranges"
                    .into(),
            );
        }
        if !errors.is_empty() {
            return Err(InputError(errors));
        }
        let accuracy = s.accuracy;
        let skill_norm = r.skill_weights.iter().sum::<f64>();
        let skill = (d.density * r.skill_weights[0]
            + d.chord * r.skill_weights[1]
            + d.jack * r.skill_weights[2])
            / skill_norm;
        let base =
            d.star_rating.powi(2) * (1.0 + d.long_note_count as f64 / d.object_count as f64).sqrt();
        let accuracy_component = accuracy.powf(r.accuracy_exponent);
        let miss_component = (1.0 - r.miss_penalty).powf(s.misses as f64);
        let combo_ratio = s.max_combo as f64 / d.object_count as f64;
        let combo_component = (1.0 - r.combo_penalty * (1.0 - combo_ratio)).max(0.0);
        let skill_component = 1.0 + skill / (1.0 + skill);
        Ok(CalculationResult {
            schema_version: 1,
            algorithm: "maniaforge-pp-v1",
            rules_profile: r.profile.clone(),
            normalized_accuracy: accuracy,
            base_pp: base,
            accuracy_component,
            miss_component,
            combo_component,
            skill_component,
            total_pp: base
                * accuracy_component
                * miss_component
                * combo_component
                * skill_component,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn fixture() -> CalculationInput {
        CalculationInput {
            schema_version: 1,
            difficulty: DifficultyAttributes {
                star_rating: 4.2,
                object_count: 100,
                long_note_count: 12,
                density: 2.0,
                chord: 1.0,
                jack: 0.5,
            },
            score: Score {
                accuracy: 0.914,
                misses: 2,
                max_combo: 60,
                judgments: Judgments {
                    perfect: 70,
                    great: 20,
                    good: 6,
                    ok: 2,
                    miss: 2,
                },
            },
            rules: Ruleset::default(),
        }
    }
    #[test]
    fn reports_reproducible_auditable_components() {
        let a = fixture().calculate().unwrap();
        let b = fixture().calculate().unwrap();
        assert_eq!(
            serde_json::to_string(&a).unwrap(),
            serde_json::to_string(&b).unwrap()
        );
        assert!(
            a.total_pp > 0.0
                && a.accuracy_component < 1.0
                && a.miss_component < 1.0
                && a.combo_component < 1.0
        );
    }
    #[test]
    fn rejects_inconsistent_score_and_unknown_schema() {
        let mut input = fixture();
        input.schema_version = 2;
        input.score.misses = 3;
        let errors = input.calculate().unwrap_err();
        assert!(errors.0.iter().any(|e| e.code == "unsupported_schema"));
        assert!(errors.0.iter().any(|e| e.code == "miss_count_mismatch"));
    }

    fn engine_input(accuracy: f64, misses: u64) -> EngineInput {
        EngineInput {
            schema_version: 1,
            ruleset: PerformanceRuleset::default(),
            chart: ChartFeaturesInput::Features {
                object_count: 100,
                long_note_count: 8,
                density: 2.0,
                chord: 1.0,
                jack: 0.5,
            },
            replay: ReplaySummary {
                accuracy,
                misses,
                max_combo: 100 - misses,
            },
        }
    }

    #[test]
    fn engine_is_monotone_bounded_and_reports_attribution() {
        let perfect = engine_input(1.0, 0).calculate().unwrap();
        let lower_accuracy = engine_input(0.9, 0).calculate().unwrap();
        let extra_miss = engine_input(1.0, 1).calculate().unwrap();
        assert!(perfect.total_pp > lower_accuracy.total_pp);
        assert!(perfect.total_pp > extra_miss.total_pp);
        assert!(perfect.total_pp.is_finite() && perfect.total_pp >= 0.0);
        assert_eq!(perfect.accuracy.multiplier, 1.0);
        assert_eq!(perfect.misses.multiplier, 1.0);
        let encoded = serde_json::to_string(&perfect).unwrap();
        assert_eq!(
            encoded,
            serde_json::to_string(&engine_input(1.0, 0).calculate().unwrap()).unwrap()
        );
    }

    #[test]
    fn engine_versions_empty_charts_and_validates_event_boundaries() {
        let mut input = engine_input(1.0, 0);
        input.ruleset.version = 2;
        assert!(input
            .calculate()
            .unwrap_err()
            .0
            .iter()
            .any(|issue| issue.code == "invalid_ruleset"));
        input.ruleset = PerformanceRuleset::default();
        input.chart = ChartFeaturesInput::Events {
            keys: 4,
            events: vec![],
        };
        let empty = input.calculate().unwrap();
        assert_eq!(empty.total_pp, 0.0);
        input.chart = ChartFeaturesInput::Events {
            keys: 4,
            events: vec![mania_parser::HitObject {
                time: -1,
                end_time: -1,
                column: 0,
                is_hold: false,
            }],
        };
        assert!(input
            .calculate()
            .unwrap_err()
            .0
            .iter()
            .any(|issue| issue.code == "invalid_chart"));
    }
}
