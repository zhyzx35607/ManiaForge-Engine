//! Deterministic local osu!mania difficulty and experimental performance estimates.
//! The versioned model is explainable and is not calibrated to proprietary scores.

use mania_parser::{Chart, TimingPoint as ParsedTimingPoint};
use mania_timing::{TimingMap, TimingPoint};
use serde::{Deserialize, Serialize};

pub const SCHEMA_VERSION: u32 = 1;
pub const ALGORITHM: &str = "maniaforge-lane-strain-v1";
pub const PERFORMANCE_MODEL: &str = "maniaforge-experimental-performance-v1";
pub const PP_SCHEMA_VERSION: u32 = 1;
pub const PP_MODEL_VERSION: &str = "maniaforge-explainable-pp-v1";

/// Chart-level attributes are explicit model inputs; no proprietary lookup is used.
#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct DifficultyAttributes {
    pub difficulty: f64,
    pub object_count: u64,
    pub length_bonus: f64,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct ScoreAccuracy {
    pub accuracy: f64,
    pub misses: u64,
    pub max_combo: u64,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct PpModelConfig {
    pub version: u32,
    pub accuracy_exponent: f64,
    pub miss_penalty: f64,
    pub combo_penalty: f64,
    pub rounding_digits: u32,
}

impl Default for PpModelConfig {
    fn default() -> Self {
        Self {
            version: 1,
            accuracy_exponent: 5.0,
            miss_penalty: 0.02,
            combo_penalty: 0.10,
            rounding_digits: 6,
        }
    }
}

#[derive(Clone, Debug, Serialize)]
pub struct PpBreakdown {
    pub model: &'static str,
    pub accuracy_component: f64,
    pub difficulty_component: f64,
    pub miss_multiplier: f64,
    pub combo_multiplier: f64,
    pub total: f64,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct ProfileEntry {
    pub id: String,
    pub performance: f64,
}

#[derive(Clone, Debug, Serialize)]
pub struct ProfileBreakdown {
    pub entries: Vec<ProfileEntry>,
    pub weighted_values: Vec<f64>,
    pub total: f64,
}

pub fn calculate_pp(
    attrs: &DifficultyAttributes,
    score: &ScoreAccuracy,
    config: &PpModelConfig,
) -> Result<PpBreakdown, String> {
    validate_pp(attrs, score, config)?;
    let accuracy_component = score.accuracy.powf(config.accuracy_exponent);
    let difficulty_component = attrs.difficulty.powi(2) * attrs.length_bonus;
    let miss_multiplier = (1.0 - config.miss_penalty).powf(score.misses as f64);
    let combo_fraction = if attrs.object_count == 0 {
        0.0
    } else {
        score.max_combo as f64 / attrs.object_count as f64
    };
    let combo_multiplier = 1.0 - config.combo_penalty * (1.0 - combo_fraction);
    let unit = 10_f64.powi(config.rounding_digits as i32);
    let round = |v: f64| (v * unit).round() / unit;
    Ok(PpBreakdown {
        model: PP_MODEL_VERSION,
        accuracy_component: round(accuracy_component),
        difficulty_component: round(difficulty_component),
        miss_multiplier: round(miss_multiplier),
        combo_multiplier: round(combo_multiplier),
        total: round(
            difficulty_component * accuracy_component * miss_multiplier * combo_multiplier,
        ),
    })
}

fn validate_pp(
    attrs: &DifficultyAttributes,
    score: &ScoreAccuracy,
    config: &PpModelConfig,
) -> Result<(), String> {
    if config.version != 1 {
        return Err("unsupported performance model version".into());
    }
    if config.rounding_digits > 12
        || !config.accuracy_exponent.is_finite()
        || config.accuracy_exponent <= 0.0
        || !config.miss_penalty.is_finite()
        || !(0.0..=1.0).contains(&config.miss_penalty)
        || !config.combo_penalty.is_finite()
        || !(0.0..=1.0).contains(&config.combo_penalty)
    {
        return Err("invalid performance model configuration".into());
    }
    if !attrs.difficulty.is_finite()
        || attrs.difficulty < 0.0
        || !attrs.length_bonus.is_finite()
        || attrs.length_bonus < 0.0
        || score.misses > attrs.object_count
        || score.max_combo > attrs.object_count
        || !score.accuracy.is_finite()
        || !(0.0..=1.0).contains(&score.accuracy)
    {
        return Err("invalid difficulty attributes or score accuracy".into());
    }
    Ok(())
}

/// Sort ties by id, then apply geometric diminishing returns with factor 0.95.
pub fn aggregate_profile(
    mut entries: Vec<ProfileEntry>,
    rounding_digits: u32,
) -> Result<ProfileBreakdown, String> {
    if rounding_digits > 12
        || entries
            .iter()
            .any(|e| !e.performance.is_finite() || e.performance < 0.0)
    {
        return Err("invalid profile performance or rounding precision".into());
    }
    entries.sort_by(|a, b| {
        b.performance
            .total_cmp(&a.performance)
            .then_with(|| a.id.cmp(&b.id))
    });
    let unit = 10_f64.powi(rounding_digits as i32);
    let weighted_values: Vec<f64> = entries
        .iter()
        .enumerate()
        .map(|(i, e)| (e.performance * 0.95_f64.powi(i as i32) * unit).round() / unit)
        .collect();
    let total = (weighted_values.iter().sum::<f64>() * unit).round() / unit;
    Ok(ProfileBreakdown {
        entries,
        weighted_values,
        total,
    })
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(default)]
pub struct AnalysisConfig {
    pub keys: Option<u8>,
    pub section_ms: i64,
    pub decay_ms: f64,
    pub skill_weights: [f64; 3],
    pub hand_movement_weight: f64,
    pub hold_weight: f64,
    pub transition_weight: f64,
    pub normalization: f64,
}

impl Default for AnalysisConfig {
    fn default() -> Self {
        Self {
            keys: None,
            section_ms: 400,
            decay_ms: 1000.0,
            skill_weights: [1.0; 3],
            hand_movement_weight: 1.0,
            hold_weight: 1.0,
            transition_weight: 1.0,
            normalization: 1.0,
        }
    }
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct HitStatistics {
    pub judged: u64,
    pub misses: u64,
    pub max_combo: u64,
    /// Accuracy as a fraction from 0 to 1.
    pub accuracy: f64,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(default)]
pub struct PerformanceConfig {
    pub accuracy_exponent: f64,
    pub miss_penalty: f64,
    pub combo_penalty: f64,
}

impl Default for PerformanceConfig {
    fn default() -> Self {
        Self {
            accuracy_exponent: 5.0,
            miss_penalty: 0.02,
            combo_penalty: 0.10,
        }
    }
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct AnalysisRequest {
    pub schema_version: u32,
    pub chart: Chart,
    #[serde(default)]
    pub config: AnalysisConfig,
    pub hit_statistics: Option<HitStatistics>,
    #[serde(default)]
    pub performance_config: PerformanceConfig,
}

#[derive(Clone, Debug, Serialize)]
pub struct PerformanceBreakdown {
    pub model: &'static str,
    pub base_rating: f64,
    pub accuracy_multiplier: f64,
    pub miss_multiplier: f64,
    pub combo_multiplier: f64,
    pub total_rating: f64,
}

#[derive(Clone, Debug, Serialize)]
pub struct AnalysisResponse {
    pub schema_version: u32,
    pub algorithm: &'static str,
    pub key_count: u8,
    pub object_count: usize,
    pub timing_segments: usize,
    pub star_rating: f64,
    pub skills: mania_difficulty::SkillComponents,
    pub lane_strain: Vec<f64>,
    pub contributing_events: Vec<mania_difficulty::ObjectContribution>,
    pub sections: Vec<mania_difficulty::SectionAttribution>,
    pub performance: Option<PerformanceBreakdown>,
    pub diagnostics: Vec<String>,
}

impl AnalysisRequest {
    pub fn analyze(&self) -> Result<AnalysisResponse, String> {
        if self.schema_version != SCHEMA_VERSION {
            return Err(format!("schema_version must be {SCHEMA_VERSION}"));
        }
        let chart = self.chart.clone();
        if let Some(keys) = self.config.keys {
            if chart.keys != keys {
                return Err("configured key count does not match parsed chart".into());
            }
        }
        if !(1..=18).contains(&chart.keys) {
            return Err("key count must be between 1 and 18".into());
        }
        // Keep chart timing points canonical and convert only uninherited tempo changes.
        let timing_points: Vec<TimingPoint> = chart
            .timing_points
            .iter()
            .filter_map(|point| match point {
                ParsedTimingPoint {
                    time,
                    beat_length,
                    uninherited: true,
                } => Some(TimingPoint::Tempo {
                    time_ms: *time,
                    beat_length_ms: *beat_length,
                }),
                _ => None,
            })
            .collect();
        let timing = if timing_points.is_empty() {
            None
        } else {
            Some(TimingMap::build(&timing_points).map_err(|error| error.to_string())?)
        };
        let config = mania_difficulty::DifficultyConfig {
            section_ms: self.config.section_ms,
            decay_ms: self.config.decay_ms,
            skill_weights: self.config.skill_weights,
            hand_movement_weight: self.config.hand_movement_weight,
            hold_weight: self.config.hold_weight,
            transition_weight: self.config.transition_weight,
            normalization: self.config.normalization,
        };
        let analysis = match &timing {
            Some(map) => mania_difficulty::analyze_with_timing(&chart, map, &config)?,
            None => mania_difficulty::analyze(&chart, &config)?,
        };
        let mut diagnostics = Vec::new();
        if analysis.objects == 0 {
            diagnostics.push("empty_chart".into());
        }
        let performance = self
            .hit_statistics
            .as_ref()
            .map(|stats| {
                calculate_performance(
                    analysis.star_rating,
                    analysis.objects,
                    stats,
                    &self.performance_config,
                )
            })
            .transpose()?;
        Ok(AnalysisResponse {
            schema_version: SCHEMA_VERSION,
            algorithm: ALGORITHM,
            key_count: chart.keys,
            object_count: analysis.objects,
            timing_segments: timing.as_ref().map_or(0, |map| map.segments().len()),
            star_rating: analysis.star_rating,
            skills: analysis.skills,
            lane_strain: analysis.column_strain,
            contributing_events: analysis.contributions,
            sections: analysis.sections,
            performance,
            diagnostics,
        })
    }
}

fn calculate_performance(
    star_rating: f64,
    objects: usize,
    stats: &HitStatistics,
    config: &PerformanceConfig,
) -> Result<PerformanceBreakdown, String> {
    if !config.accuracy_exponent.is_finite()
        || config.accuracy_exponent <= 0.0
        || !config.miss_penalty.is_finite()
        || !(0.0..=1.0).contains(&config.miss_penalty)
        || !config.combo_penalty.is_finite()
        || !(0.0..=1.0).contains(&config.combo_penalty)
    {
        return Err("performance configuration is outside supported ranges".into());
    }
    if stats.judged != objects as u64
        || stats.misses > stats.judged
        || stats.max_combo > stats.judged
        || !stats.accuracy.is_finite()
        || !(0.0..=1.0).contains(&stats.accuracy)
    {
        return Err(
            "hit statistics must cover the chart and contain valid accuracy, misses, and combo"
                .into(),
        );
    }
    if objects == 0 {
        return Ok(PerformanceBreakdown {
            model: PERFORMANCE_MODEL,
            base_rating: 0.0,
            accuracy_multiplier: 0.0,
            miss_multiplier: 1.0,
            combo_multiplier: 0.0,
            total_rating: 0.0,
        });
    }
    let accuracy_multiplier = stats.accuracy.powf(config.accuracy_exponent);
    let miss_multiplier = (1.0 - config.miss_penalty).powf(stats.misses as f64);
    let combo_multiplier =
        (1.0 - config.combo_penalty * (1.0 - stats.max_combo as f64 / objects as f64)).max(0.0);
    let base_rating = star_rating.powi(2) * (1.0 + objects as f64 / 1500.0).ln_1p();
    Ok(PerformanceBreakdown {
        model: PERFORMANCE_MODEL,
        base_rating,
        accuracy_multiplier,
        miss_multiplier,
        combo_multiplier,
        total_rating: base_rating * accuracy_multiplier * miss_multiplier * combo_multiplier,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn request(chart: Chart) -> AnalysisRequest {
        AnalysisRequest {
            schema_version: 1,
            chart,
            config: AnalysisConfig::default(),
            hit_statistics: None,
            performance_config: PerformanceConfig::default(),
        }
    }

    #[test]
    fn event_order_chords_timing_and_rating_are_explainable() {
        let chart: Chart = serde_json::from_str(r#"{"keys":4,"timing_points":[{"time":0.0,"beat_length":500.0,"uninherited":true},{"time":1000.0,"beat_length":250.0,"uninherited":true}],"hit_objects":[{"time":1000,"end_time":1000,"column":1,"is_hold":false},{"time":0,"end_time":0,"column":0,"is_hold":false},{"time":1000,"end_time":1000,"column":2,"is_hold":false}]}"#).unwrap();
        let response = request(chart).analyze().unwrap();
        assert_eq!(response.object_count, 3);
        assert_eq!(response.timing_segments, 2);
        assert_eq!(response.contributing_events[0].time, 0);
        assert_eq!(response.contributing_events[1].time, 1000);
        assert!(response.skills.chord > 0.0);
        assert!(response.star_rating.is_finite());
    }

    #[test]
    fn validates_key_mismatch_and_performance_statistics() {
        let mut input = request(Chart {
            keys: 4,
            ..Chart::default()
        });
        input.config.keys = Some(5);
        assert!(input.analyze().is_err());
        input.config.keys = None;
        input.hit_statistics = Some(HitStatistics {
            judged: 1,
            misses: 0,
            max_combo: 1,
            accuracy: 1.0,
        });
        assert!(input.analyze().is_err());
    }

    #[test]
    fn pp_components_validate_and_profile_order_is_stable() {
        let attrs = DifficultyAttributes {
            difficulty: 4.0,
            object_count: 100,
            length_bonus: 1.2,
        };
        let perfect = ScoreAccuracy {
            accuracy: 1.0,
            misses: 0,
            max_combo: 100,
        };
        let mut lower = perfect.clone();
        lower.accuracy = 0.9;
        let a = calculate_pp(&attrs, &perfect, &PpModelConfig::default()).unwrap();
        let b = calculate_pp(&attrs, &lower, &PpModelConfig::default()).unwrap();
        assert!(a.total > b.total);
        assert_eq!(a.total, 19.2);
        let profile = aggregate_profile(
            vec![
                ProfileEntry {
                    id: "z".into(),
                    performance: 10.0,
                },
                ProfileEntry {
                    id: "a".into(),
                    performance: 10.0,
                },
            ],
            6,
        )
        .unwrap();
        assert_eq!(profile.entries[0].id, "a");
        assert_eq!(profile.weighted_values, vec![10.0, 9.5]);
        let mut invalid = perfect;
        invalid.accuracy = f64::NAN;
        assert!(calculate_pp(&attrs, &invalid, &PpModelConfig::default()).is_err());
    }
}
