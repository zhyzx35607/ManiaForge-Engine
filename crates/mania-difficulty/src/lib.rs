//! Deterministic, explainable mania chart analysis. Ratings are estimates from
//! this crate's transparent model and do not claim compatibility with any game.
use mania_parser::{Chart, HitObject};
use serde::Serialize;

mod calibrated;
pub use calibrated::{
    estimate, CalibratedAnalysis, CalibratedConfig, FeatureContributions, SectionEvidence,
};

#[derive(Clone, Debug, Serialize)]
pub struct Difficulty {
    pub star_rating: f64,
    pub pp: f64,
    pub jack: f64,
    pub chordjack: f64,
    pub stream: f64,
    pub jumpstream: f64,
    pub handstream: f64,
    pub tech: f64,
    pub ln: f64,
    pub column_strain: Vec<f64>,
}

#[derive(Clone, Debug)]
pub struct DifficultyConfig {
    pub window_ms: i64,
    pub decay_ms: f64,
    pub skill_weights: [f64; 5],
    pub normalization: f64,
}
impl Default for DifficultyConfig {
    fn default() -> Self {
        Self {
            window_ms: 400,
            decay_ms: _decay(),
            skill_weights: [1.0; 5],
            normalization: 1.0,
        }
    }
}
fn _decay() -> f64 {
    1000.0
}
impl DifficultyConfig {
    pub fn validate(&self) -> Result<(), String> {
        if self.window_ms <= 0
            || !self.decay_ms.is_finite()
            || self.decay_ms <= 0.0
            || !self.normalization.is_finite()
            || self.normalization <= 0.0
            || self
                .skill_weights
                .iter()
                .any(|w| !w.is_finite() || *w < 0.0)
        {
            return Err("difficulty config requires positive finite window, decay and normalization, and finite nonnegative weights".into());
        }
        Ok(())
    }
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct ObjectContribution {
    pub index: usize,
    pub time: i64,
    pub lane: u8,
    pub lane_density: f64,
    pub jack: f64,
    pub chord: f64,
    pub hand_alternation: f64,
    pub hold: f64,
}
#[derive(Clone, Debug, Serialize)]
pub struct Analysis {
    pub schema_version: u32,
    pub algorithm: &'static str,
    pub objects: usize,
    pub star_rating: f64,
    pub skills: SkillComponents,
    pub column_strain: Vec<f64>,
    pub contributions: Vec<ObjectContribution>,
}
#[derive(Clone, Debug, Serialize)]
pub struct SkillComponents {
    pub lane_density: f64,
    pub jack: f64,
    pub chord: f64,
    pub hand_alternation: f64,
    pub hold: f64,
}

/// Analyzes objects in stable `(time, original order)` order. Each fixed window
/// contributes its peak component strain. Final skill estimates are weighted,
/// normalized square roots of the sum of squared window peaks.
pub fn analyze(chart: &Chart, config: &DifficultyConfig) -> Result<Analysis, String> {
    config.validate()?;
    let keys = usize::from(chart.keys.max(1));
    let mut ordered: Vec<(usize, &HitObject)> = chart.hit_objects.iter().enumerate().collect();
    ordered.sort_by_key(|(index, object)| (object.time, *index));
    let mut previous = vec![None::<i64>; keys];
    let mut column = vec![0.0; keys];
    let mut contributions = Vec::with_capacity(ordered.len());
    let mut windows: Vec<[f64; 5]> = Vec::new();
    let mut win_start = None;
    let mut current = [0.0_f64; 5];
    let mut last_lane: Option<(usize, i64)> = None;
    let mut index = 0;
    while index < ordered.len() {
        let time = ordered[index].1.time;
        let mut end = index + 1;
        while end < ordered.len() && ordered[end].1.time == time {
            end += 1;
        }
        if win_start.is_some_and(|start| time.saturating_sub(start) >= config.window_ms) {
            windows.push(current);
            current = [0.0; 5];
            win_start = Some(time);
        }
        win_start.get_or_insert(time);
        let chord_size = end - index;
        let mut at_time = Vec::with_capacity(chord_size);
        for &(original, object) in &ordered[index..end] {
            let lane = usize::from(object.column).min(keys - 1);
            let gap = previous[lane].map_or(config.decay_ms, |last| {
                time.saturating_sub(last).max(1) as f64
            });
            let density = 1000.0 / gap;
            let jack = if previous[lane].is_some() {
                density.sqrt()
            } else {
                0.0
            };
            let chord = (chord_size.saturating_sub(1)) as f64 / keys as f64;
            let alternation = last_lane.map_or(0.0, |(last, last_time)| {
                if last != lane && time > last_time {
                    (1000.0 / time.saturating_sub(last_time).max(1) as f64).sqrt()
                } else {
                    0.0
                }
            });
            let hold = if object.is_hold {
                1.0 + (object.end_time.saturating_sub(time).max(0) as f64 / 1000.0).min(4.0)
            } else {
                0.0
            };
            current[0] += density;
            current[1] += jack;
            current[2] += chord;
            current[3] += alternation;
            current[4] += hold;
            let elapsed =
                previous[lane].map_or(0.0, |last| time.saturating_sub(last).max(0) as f64);
            column[lane] = column[lane] * (-elapsed / config.decay_ms).exp() + 1.0 + density.sqrt();
            previous[lane] = Some(time);
            last_lane = Some((lane, time));
            at_time.push(ObjectContribution {
                index: original,
                time,
                lane: object.column,
                lane_density: density,
                jack,
                chord,
                hand_alternation: alternation,
                hold,
            });
        }
        contributions.extend(at_time);
        index = end;
    }
    if !ordered.is_empty() {
        windows.push(current);
    }
    let weights = config.skill_weights;
    let values: [f64; 5] = std::array::from_fn(|skill| {
        windows
            .iter()
            .map(|peak| peak[skill] * peak[skill])
            .sum::<f64>()
            .sqrt()
            * weights[skill]
            / config.normalization
    });
    let skills = SkillComponents {
        lane_density: values[0],
        jack: values[1],
        chord: values[2],
        hand_alternation: values[3],
        hold: values[4],
    };
    let star_rating = values.iter().map(|value| value * value).sum::<f64>().sqrt();
    Ok(Analysis {
        schema_version: 1,
        algorithm: "maniaforge-window-strain-v1",
        objects: ordered.len(),
        star_rating,
        skills,
        column_strain: column,
        contributions,
    })
}

#[derive(Clone, Debug)]
pub struct PerformanceConfig {
    pub miss_penalty: f64,
    pub combo_penalty: f64,
}
impl Default for PerformanceConfig {
    fn default() -> Self {
        Self {
            miss_penalty: 0.02,
            combo_penalty: 0.10,
        }
    }
}
#[derive(Clone, Debug)]
pub struct ReplayStats {
    pub judged: usize,
    pub misses: usize,
    pub max_combo: Option<usize>,
    pub accuracy: Option<f64>,
}
#[derive(Clone, Debug, Serialize)]
pub struct PerformanceRating {
    pub rating: Option<f64>,
    pub valid: bool,
    pub reason: Option<String>,
}
pub fn performance_rating(
    difficulty: &Analysis,
    replay: &ReplayStats,
    config: &PerformanceConfig,
) -> PerformanceRating {
    let invalid = |reason: &str| PerformanceRating {
        rating: None,
        valid: false,
        reason: Some(reason.into()),
    };
    if !config.miss_penalty.is_finite()
        || config.miss_penalty < 0.0
        || !config.combo_penalty.is_finite()
        || config.combo_penalty < 0.0
    {
        return invalid("invalid penalty configuration");
    }
    let Some(accuracy) = replay.accuracy else {
        return invalid("accuracy is incomplete");
    };
    if replay.judged == 0
        || replay.misses > replay.judged
        || !accuracy.is_finite()
        || !(0.0..=1.0).contains(&accuracy)
    {
        return invalid("replay statistics are invalid");
    }
    let Some(combo) = replay.max_combo else {
        return invalid("maximum combo is incomplete");
    };
    if combo > replay.judged || !difficulty.star_rating.is_finite() || difficulty.star_rating < 0.0
    {
        return invalid("difficulty or combo is invalid");
    }
    let miss_factor = (1.0 - config.miss_penalty)
        .max(0.0)
        .powf(replay.misses as f64);
    let combo_ratio = combo as f64 / replay.judged as f64;
    PerformanceRating {
        rating: Some(
            difficulty.star_rating.powf(2.0)
                * accuracy.powf(5.0)
                * miss_factor
                * (1.0 - config.combo_penalty * (1.0 - combo_ratio)).max(0.0),
        ),
        valid: true,
        reason: None,
    }
}

pub fn calculate(chart: &Chart) -> Difficulty {
    let analysis = analyze(chart, &DifficultyConfig::default()).expect("default config is valid");
    let skills = analysis.skills;
    let count = analysis.objects as f64;
    let pp = analysis.star_rating.powf(2.2) * (1.0 + count / 1500.0).ln_1p();
    Difficulty {
        star_rating: analysis.star_rating,
        pp,
        jack: skills.jack,
        chordjack: skills.chord,
        stream: skills.lane_density,
        jumpstream: skills.chord,
        handstream: skills.chord,
        tech: skills.hand_alternation,
        ln: skills.hold,
        column_strain: analysis.column_strain,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn explanations_and_replay_validation_are_consistent() {
        let chart = mania_parser::parse("[General]\nMode:3\n[Difficulty]\nCircleSize:4\n[HitObjects]\n64,192,0,1,0\n192,192,100,1,0\n64,192,200,1,0").unwrap();
        let analysis = analyze(&chart, &DifficultyConfig::default()).unwrap();
        assert_eq!(analysis.contributions.len(), 3);
        assert!(analysis.skills.jack > 0.0 && analysis.star_rating.is_finite());
        let valid = performance_rating(
            &analysis,
            &ReplayStats {
                judged: 3,
                misses: 0,
                max_combo: Some(3),
                accuracy: Some(1.0),
            },
            &PerformanceConfig::default(),
        );
        assert!(valid.valid && valid.rating.unwrap() > 0.0);
        let incomplete = performance_rating(
            &analysis,
            &ReplayStats {
                judged: 3,
                misses: 0,
                max_combo: None,
                accuracy: Some(1.0),
            },
            &PerformanceConfig::default(),
        );
        assert!(!incomplete.valid && incomplete.rating.is_none());
    }
}
