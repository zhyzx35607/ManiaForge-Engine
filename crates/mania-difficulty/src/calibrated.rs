use mania_parser::Chart;
use serde::Serialize;

#[derive(Clone, Debug)]
pub struct CalibratedConfig {
    pub version: u32,
    pub section_ms: i64,
    pub decay_ms: f64,
    /// Weights for strain, hand load, lane load, pattern complexity, and bursts.
    pub weights: [f64; 5],
    pub calibration: f64,
}
impl Default for CalibratedConfig {
    fn default() -> Self {
        Self {
            version: 1,
            section_ms: 1000,
            decay_ms: 1200.0,
            weights: [0.34, 0.18, 0.20, 0.16, 0.12],
            calibration: 1.0,
        }
    }
}
impl CalibratedConfig {
    pub fn validate(&self) -> Result<(), String> {
        if self.version != 1
            || self.section_ms <= 0
            || !self.decay_ms.is_finite()
            || self.decay_ms <= 0.0
            || !self.calibration.is_finite()
            || self.calibration <= 0.0
            || self.weights.iter().any(|w| !w.is_finite() || *w < 0.0)
            || self.weights.iter().sum::<f64>() <= 0.0
        {
            return Err("calibrated config requires version 1, positive finite timing/calibration, and finite nonnegative weights".into());
        }
        Ok(())
    }
}
#[derive(Clone, Debug, Serialize)]
pub struct SectionEvidence {
    pub start_time: i64,
    pub objects: usize,
    pub strain: f64,
    pub hand_load: f64,
    pub lane_load: f64,
    pub pattern: f64,
    pub burst: f64,
}
#[derive(Clone, Debug, Serialize)]
pub struct FeatureContributions {
    pub strain: f64,
    pub hand_load: f64,
    pub lane_load: f64,
    pub pattern: f64,
    pub bursts: f64,
}
#[derive(Clone, Debug, Serialize)]
pub struct CalibratedAnalysis {
    pub schema_version: u32,
    pub algorithm: &'static str,
    pub score: f64,
    pub uncertainty: f64,
    pub uncertainty_flags: Vec<String>,
    pub contributions: FeatureContributions,
    pub sections: Vec<SectionEvidence>,
}

/// Rule-based section model. Input object ordering is irrelevant; ties are stable by lane.
pub fn estimate(chart: &Chart, config: &CalibratedConfig) -> Result<CalibratedAnalysis, String> {
    config.validate()?;
    if !(1..=18).contains(&chart.keys) {
        return Err("chart keys must be between 1 and 18".into());
    }
    if chart.hit_objects.iter().any(|o| {
        o.time < 0
            || o.end_time < o.time
            || o.column >= chart.keys
            || (o.is_hold && o.end_time == o.time)
    }) {
        return Err("chart has an invalid time, hold duration, or lane".into());
    }
    let mut objects = chart.hit_objects.iter().collect::<Vec<_>>();
    objects.sort_by_key(|o| (o.time, o.column));
    let mut sections = Vec::new();
    let mut lane_last = vec![None::<i64>; chart.keys as usize];
    let mut lane_state = vec![0.0; chart.keys as usize];
    let mut at = 0;
    while at < objects.len() {
        let start = objects[at].time / config.section_ms * config.section_ms;
        let end_time = start.saturating_add(config.section_ms);
        let mut strain = 0.0;
        let mut hand = 0.0;
        let mut lane = 0.0;
        let mut pattern = 0.0;
        let begin = at;
        let mut last_lane = None;
        while at < objects.len() && objects[at].time < end_time {
            let time = objects[at].time;
            let mut end = at + 1;
            while end < objects.len() && objects[end].time == time {
                end += 1;
            }
            let chord = end - at;
            for obj in &objects[at..end] {
                let ix = obj.column as usize;
                let gap = lane_last[ix].map_or(config.decay_ms, |prev| {
                    time.saturating_sub(prev).max(1) as f64
                });
                let density = (1000.0 / gap).min(20.0);
                lane_state[ix] = lane_state[ix] * (-gap / config.decay_ms).exp() + density;
                lane += density;
                hand += density
                    * if ix < chart.keys as usize / 2 {
                        1.0
                    } else {
                        1.0
                    };
                pattern += if last_lane.is_some_and(|prev| prev == ix) {
                    1.0
                } else {
                    0.25
                };
                if obj.is_hold {
                    pattern += ((obj.end_time - time) as f64 / 2000.0).min(2.0);
                }
                strain += density.sqrt();
                lane_last[ix] = Some(time);
                last_lane = Some(ix);
            }
            if chord > 1 {
                pattern += (chord - 1) as f64 * 0.75;
            }
            at = end;
        }
        let count = at - begin;
        let secs = config.section_ms as f64 / 1000.0;
        let burst = (count as f64 / secs).max(0.0);
        let n = (count.max(1) as f64).sqrt();
        sections.push(SectionEvidence {
            start_time: start,
            objects: count,
            strain: strain / n,
            hand_load: hand / n,
            lane_load: lane_state.iter().sum::<f64>() / (chart.keys as f64).sqrt(),
            pattern: pattern / n,
            burst,
        });
    }
    let peaks = std::array::from_fn::<_, 5, _>(|i| {
        sections
            .iter()
            .map(|s| match i {
                0 => s.strain,
                1 => s.hand_load,
                2 => s.lane_load,
                3 => s.pattern,
                _ => s.burst,
            })
            .fold(0.0_f64, f64::max)
    });
    let raw = peaks.map(|v| (v / config.calibration).ln_1p());
    let norm = config.weights.iter().sum::<f64>();
    let denom = config
        .weights
        .iter()
        .zip(raw)
        .map(|(w, v)| w * v)
        .sum::<f64>()
        / norm;
    let score = 20.0 * (1.0 - (-denom / 5.0).exp());
    let values = config.weights.map(|w| score * w / norm);
    let mut uncertainty_flags = Vec::new();
    if objects.len() < 16 {
        uncertainty_flags.push("sparse_chart".into());
    }
    if peaks.iter().any(|v| *v > 20.0) {
        uncertainty_flags.push("extreme_profile".into());
    }
    let uncertainty = (0.08
        + if objects.len() < 16 { 0.25 } else { 0.0 }
        + if peaks.iter().any(|v| *v > 20.0) {
            0.20
        } else {
            0.0
        })
    .min(0.75);
    Ok(CalibratedAnalysis {
        schema_version: 1,
        algorithm: "maniaforge-calibrated-sections-v1",
        score,
        uncertainty,
        uncertainty_flags,
        contributions: FeatureContributions {
            strain: values[0],
            hand_load: values[1],
            lane_load: values[2],
            pattern: values[3],
            bursts: values[4],
        },
        sections,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn validates_inputs_and_explanations_sum_to_bounded_score() {
        let mut chart = mania_parser::parse("[General]\nMode:3\n[Difficulty]\nCircleSize:4\n[HitObjects]\n64,192,0,1,0\n192,192,100,1,0\n64,192,200,1,0").unwrap();
        let result = estimate(&chart, &CalibratedConfig::default()).unwrap();
        let sum = result.contributions.strain
            + result.contributions.hand_load
            + result.contributions.lane_load
            + result.contributions.pattern
            + result.contributions.bursts;
        assert!((sum - result.score).abs() < 1e-12 && (0.0..=20.0).contains(&result.score));
        assert!(result
            .uncertainty_flags
            .contains(&"sparse_chart".to_string()));
        chart.hit_objects[0].column = 8;
        assert!(estimate(&chart, &CalibratedConfig::default()).is_err());
    }
}
