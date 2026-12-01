//! Deterministic local Mania chart and replay rating contract.

use mania_parser::Chart;
use serde::{Deserialize, Serialize};

pub const RATING_VERSION: &str = "maniaforge-rating-v1";

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ChartFeatures {
    pub schema_version: u32,
    pub keys: u8,
    pub objects: Vec<FeatureObject>,
    #[serde(default)]
    pub timing: Vec<TimingFeature>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct FeatureObject {
    pub time_ms: i64,
    pub lane: u8,
    #[serde(default)]
    pub hold_ms: u32,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct TimingFeature {
    pub time_ms: i64,
    pub beat_length_ms: f64,
}

impl From<&Chart> for ChartFeatures {
    fn from(chart: &Chart) -> Self {
        Self {
            schema_version: 1,
            keys: chart.keys,
            objects: chart
                .hit_objects
                .iter()
                .map(|o| FeatureObject {
                    time_ms: o.time,
                    lane: o.column,
                    hold_ms: if o.is_hold {
                        o.end_time.saturating_sub(o.time).min(u32::MAX as i64) as u32
                    } else {
                        0
                    },
                })
                .collect(),
            timing: chart
                .timing_points
                .iter()
                .filter_map(|p| {
                    p.bpm().map(|bpm| TimingFeature {
                        time_ms: p.time as i64,
                        beat_length_ms: 60000.0 / bpm,
                    })
                })
                .collect(),
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct RatingConfig {
    pub schema_version: u32,
    pub section_ms: i64,
    pub decay_ms: f64,
    pub weights: [f64; 3],
    pub calibration: f64,
    pub combo_penalty: f64,
    pub miss_penalty: f64,
}

impl Default for RatingConfig {
    fn default() -> Self {
        Self {
            schema_version: 1,
            section_ms: 400,
            decay_ms: 1000.0,
            weights: [0.45, 0.3, 0.25],
            calibration: 1.0,
            combo_penalty: 0.1,
            miss_penalty: 0.02,
        }
    }
}

impl RatingConfig {
    pub fn validate(&self) -> Result<(), String> {
        if self.schema_version != 1
            || self.section_ms <= 0
            || !self.decay_ms.is_finite()
            || self.decay_ms <= 0.0
            || !self.calibration.is_finite()
            || self.calibration <= 0.0
            || self.weights.iter().any(|x| !x.is_finite() || *x < 0.0)
            || self.weights.iter().sum::<f64>() <= 0.0
            || !self.combo_penalty.is_finite()
            || !(0.0..=1.0).contains(&self.combo_penalty)
            || !self.miss_penalty.is_finite()
            || !(0.0..=1.0).contains(&self.miss_penalty)
        {
            return Err("unsupported or invalid rating configuration".into());
        }
        Ok(())
    }
}

#[derive(Clone, Debug, Serialize)]
pub struct SectionScore {
    pub start_time_ms: i64,
    pub objects: usize,
    pub strain: f64,
    pub density: f64,
    pub pattern: f64,
    pub weighted: f64,
}

#[derive(Clone, Debug, Serialize)]
pub struct RatingResult {
    pub rating_version: &'static str,
    pub difficulty: f64,
    pub performance_points: f64,
    pub accuracy: f64,
    pub combo_ratio: f64,
    pub misses: u64,
    pub components: Components,
    pub sections: Vec<SectionScore>,
    pub diagnostics: Vec<String>,
}

#[derive(Clone, Debug, Serialize)]
pub struct Components {
    pub strain: f64,
    pub density: f64,
    pub pattern: f64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ReplayInput {
    pub accuracy: f64,
    pub max_combo: u64,
    pub misses: u64,
}

pub fn rate(
    chart: &ChartFeatures,
    replay: &ReplayInput,
    config: &RatingConfig,
) -> Result<RatingResult, String> {
    config.validate()?;
    if chart.schema_version != 1 {
        return Err("unsupported chart feature schema version".into());
    }
    if !(1..=18).contains(&chart.keys) {
        return Err("unsupported chart key count".into());
    }
    if chart
        .objects
        .iter()
        .any(|o| o.time_ms < 0 || o.lane >= chart.keys)
    {
        return Err("invalid chart timing or lane".into());
    }
    if chart
        .timing
        .iter()
        .any(|t| t.time_ms < 0 || !t.beat_length_ms.is_finite() || t.beat_length_ms <= 0.0)
    {
        return Err("invalid timing data".into());
    }
    if !replay.accuracy.is_finite()
        || !(0.0..=1.0).contains(&replay.accuracy)
        || replay.misses as usize > chart.objects.len()
        || replay.max_combo > chart.objects.len() as u64
    {
        return Err("invalid replay accuracy, combo, or miss count".into());
    }
    let mut objects = chart.objects.iter().collect::<Vec<_>>();
    objects.sort_by_key(|o| (o.time_ms, o.lane));
    let mut sections = Vec::new();
    let mut lane_last = vec![None::<i64>; chart.keys as usize];
    let mut pos = 0;
    while pos < objects.len() {
        let start = objects[pos].time_ms / config.section_ms * config.section_ms;
        let stop = start.saturating_add(config.section_ms);
        let mut strain = 0.0;
        let mut density = 0.0;
        let mut pattern = 0.0;
        let begin = pos;
        let mut prior_lane = None;
        while pos < objects.len() && objects[pos].time_ms < stop {
            let o = objects[pos];
            let lane = o.lane as usize;
            let gap = lane_last[lane].map_or(config.decay_ms, |p| {
                o.time_ms.saturating_sub(p).max(1) as f64
            });
            let load = (1000.0 / gap).min(20.0);
            density += load;
            strain += load.sqrt();
            pattern += if prior_lane == Some(o.lane) {
                1.0
            } else {
                0.25
            } + (o.hold_ms as f64 / 2000.0).min(2.0);
            prior_lane = Some(o.lane);
            lane_last[lane] = Some(o.time_ms);
            pos += 1;
        }
        let count = pos - begin;
        let norm = (count.max(1) as f64).sqrt();
        strain /= norm;
        density /= norm;
        pattern /= norm;
        let components = [strain, density, pattern].map(|v| (v / config.calibration).ln_1p());
        let norm_weights = config.weights.iter().sum::<f64>();
        let weighted = config
            .weights
            .iter()
            .zip(components)
            .map(|(w, v)| w * v)
            .sum::<f64>()
            / norm_weights;
        sections.push(SectionScore {
            start_time_ms: start,
            objects: count,
            strain,
            density,
            pattern,
            weighted,
        });
    }
    let peaks = [0, 1, 2].map(|i| {
        sections
            .iter()
            .map(|s| match i {
                0 => s.strain,
                1 => s.density,
                _ => s.pattern,
            })
            .fold(0.0_f64, f64::max)
    });
    let norm_weights = config.weights.iter().sum::<f64>();
    let scaled = config
        .weights
        .iter()
        .zip(peaks)
        .map(|(w, v)| w * (v / config.calibration).ln_1p())
        .sum::<f64>()
        / norm_weights;
    let difficulty = 20.0 * (1.0 - (-scaled / 5.0).exp());
    let combo_ratio = if chart.objects.is_empty() {
        0.0
    } else {
        replay.max_combo as f64 / chart.objects.len() as f64
    };
    // Accuracy is raised to the fifth power. Combo scales linearly by lost combo fraction, while every miss applies the configured multiplicative penalty.
    let performance_points = difficulty.powi(2)
        * replay.accuracy.powi(5)
        * (1.0 - config.combo_penalty * (1.0 - combo_ratio))
        * (1.0 - config.miss_penalty).powf(replay.misses as f64);
    let mut diagnostics = Vec::new();
    if chart.objects.is_empty() {
        diagnostics.push("empty_chart".into());
    }
    if chart.timing.is_empty() {
        diagnostics.push("timing_unavailable_default_millisecond_density".into());
    }
    Ok(RatingResult {
        rating_version: RATING_VERSION,
        difficulty,
        performance_points,
        accuracy: replay.accuracy,
        combo_ratio,
        misses: replay.misses,
        components: Components {
            strain: peaks[0],
            density: peaks[1],
            pattern: peaks[2],
        },
        sections,
        diagnostics,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn ratings_are_stable_and_reject_invalid_timing() {
        let chart = ChartFeatures {
            schema_version: 1,
            keys: 4,
            objects: (0..40)
                .map(|i| FeatureObject {
                    time_ms: i * 100,
                    lane: (i % 4) as u8,
                    hold_ms: 0,
                })
                .collect(),
            timing: vec![],
        };
        let replay = ReplayInput {
            accuracy: 0.98,
            max_combo: 35,
            misses: 1,
        };
        let first = rate(&chart, &replay, &RatingConfig::default()).unwrap();
        let second = rate(&chart, &replay, &RatingConfig::default()).unwrap();
        assert_eq!(
            serde_json::to_vec(&first).unwrap(),
            serde_json::to_vec(&second).unwrap()
        );
        let json = serde_json::to_value(&first).unwrap();
        assert_eq!(json["rating_version"], RATING_VERSION);
        assert_eq!(json["components"]["strain"], first.components.strain);
        assert!(json["diagnostics"].is_array());
        let mut invalid = chart;
        invalid.timing.push(TimingFeature {
            time_ms: -1,
            beat_length_ms: 500.0,
        });
        assert!(rate(&invalid, &replay, &RatingConfig::default()).is_err());
    }
}
