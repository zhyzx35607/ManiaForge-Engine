//! Explainable, deterministic mania difficulty estimates. Ratings and the
//! performance model are local heuristics and make no claim of official compatibility.
use mania_parser::{Chart, HitObject};
use serde::Serialize;

#[derive(Clone, Debug)]
pub struct DifficultyConfig {
    pub section_ms: i64,
    pub decay_ms: f64,
    /// Density, chord load, and jack/repetition weights.
    pub skill_weights: [f64; 3],
    pub normalization: f64,
}
impl Default for DifficultyConfig {
    fn default() -> Self {
        Self {
            section_ms: 400,
            decay_ms: 1000.0,
            skill_weights: [1.0; 3],
            normalization: 1.0,
        }
    }
}
impl DifficultyConfig {
    pub fn validate(&self) -> Result<(), String> {
        if self.section_ms <= 0
            || !self.decay_ms.is_finite()
            || self.decay_ms <= 0.0
            || !self.normalization.is_finite()
            || self.normalization <= 0.0
            || self
                .skill_weights
                .iter()
                .any(|w| !w.is_finite() || *w < 0.0)
            || self.skill_weights.iter().sum::<f64>() == 0.0
        {
            return Err("section and decay times and normalization must be positive; skill weights must be finite, nonnegative, and not all zero".into());
        }
        Ok(())
    }
}

#[derive(Clone, Debug, Serialize)]
pub struct DifficultyResult {
    pub schema_version: u32,
    pub algorithm: &'static str,
    pub pp_model: &'static str,
    pub object_count: usize,
    pub star_rating: f64,
    pub performance_points: f64,
    pub skills: SkillComponents,
    pub lane_strain: Vec<f64>,
    pub sections: Vec<SectionAttribution>,
    pub diagnostics: Vec<String>,
}
#[derive(Clone, Debug, Serialize)]
pub struct SkillComponents {
    pub density: f64,
    pub chord: f64,
    pub jack: f64,
}
#[derive(Clone, Debug, Serialize)]
pub struct SectionAttribution {
    pub start_time: i64,
    pub object_count: usize,
    pub density: f64,
    pub chord: f64,
    pub jack: f64,
    pub dominant_skill: &'static str,
    pub note_indices: Vec<usize>,
}
#[derive(Clone, Debug, Serialize)]
pub struct ObjectContribution {
    pub index: usize,
    pub time: i64,
    pub lane: u8,
    pub density: f64,
    pub chord: f64,
    pub jack: f64,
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
    pub sections: Vec<SectionAttribution>,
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
    pub model: &'static str,
    pub rating: Option<f64>,
    pub valid: bool,
    pub reason: Option<String>,
}

/// Local replay scoring model. Its output is not official game PP.
pub fn performance_rating(
    difficulty: &Analysis,
    replay: &ReplayStats,
    config: &PerformanceConfig,
) -> PerformanceRating {
    let invalid = |reason: &str| PerformanceRating {
        model: "maniaforge-local-pp-v1",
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
    let Some(combo) = replay.max_combo else {
        return invalid("maximum combo is incomplete");
    };
    if replay.judged == 0
        || replay.misses > replay.judged
        || combo > replay.judged
        || !accuracy.is_finite()
        || !(0.0..=1.0).contains(&accuracy)
        || !difficulty.star_rating.is_finite()
        || difficulty.star_rating < 0.0
    {
        return invalid("replay or difficulty statistics are invalid");
    }
    let miss_factor = (1.0 - config.miss_penalty)
        .max(0.0)
        .powf(replay.misses as f64);
    let combo_ratio = combo as f64 / replay.judged as f64;
    PerformanceRating {
        model: "maniaforge-local-pp-v1",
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

/// Analyze stable `(time, original index)` note order. Section peaks aggregate
/// exponentially decayed lane states; each section retains original note indices.
pub fn analyze(chart: &Chart, config: &DifficultyConfig) -> Result<Analysis, String> {
    config.validate()?;
    if !(1..=18).contains(&chart.keys)
        || chart.hit_objects.iter().any(|o| {
            o.time < 0
                || o.end_time < o.time
                || o.column >= chart.keys
                || (o.is_hold && o.end_time == o.time)
        })
    {
        return Err("chart has invalid key count, time, hold duration, or lane".into());
    }
    let lanes = usize::from(chart.keys);
    let mut ordered: Vec<(usize, &HitObject)> = chart.hit_objects.iter().enumerate().collect();
    ordered.sort_by_key(|(i, o)| (o.time, *i));
    let mut lane_last = vec![None::<i64>; lanes];
    let mut lane_state = vec![0.0; lanes];
    let mut contributions = Vec::with_capacity(ordered.len());
    let mut sections = Vec::new();
    let mut at = 0;
    while at < ordered.len() {
        let start = ordered[at].1.time / config.section_ms * config.section_ms;
        let stop = start.saturating_add(config.section_ms);
        let mut evidence = SectionAttribution {
            start_time: start,
            object_count: 0,
            density: 0.0,
            chord: 0.0,
            jack: 0.0,
            dominant_skill: "density",
            note_indices: Vec::new(),
        };
        while at < ordered.len() && ordered[at].1.time < stop {
            let time = ordered[at].1.time;
            let mut end = at + 1;
            while end < ordered.len() && ordered[end].1.time == time {
                end += 1;
            }
            let chord_size = end - at;
            for &(index, obj) in &ordered[at..end] {
                let lane = usize::from(obj.column);
                let gap = lane_last[lane].map_or(config.decay_ms, |last| {
                    time.saturating_sub(last).max(1) as f64
                });
                let raw_density = (1000.0 / gap).min(20.0);
                lane_state[lane] = lane_state[lane] * (-gap / config.decay_ms).exp() + raw_density;
                let density = lane_state[lane];
                let jack = if lane_last[lane].is_some() {
                    raw_density.sqrt()
                } else {
                    0.0
                };
                let chord = chord_size.saturating_sub(1) as f64 / lanes as f64;
                evidence.density += density;
                evidence.jack += jack;
                evidence.chord += chord;
                evidence.note_indices.push(index);
                contributions.push(ObjectContribution {
                    index,
                    time,
                    lane: obj.column,
                    density,
                    chord,
                    jack,
                });
                lane_last[lane] = Some(time);
            }
            evidence.object_count += chord_size;
            at = end;
        }
        let n = (evidence.object_count.max(1) as f64).sqrt();
        evidence.density /= n;
        evidence.chord /= n;
        evidence.jack /= n;
        evidence.dominant_skill =
            if evidence.chord >= evidence.density && evidence.chord >= evidence.jack {
                "chord"
            } else if evidence.jack >= evidence.density {
                "jack"
            } else {
                "density"
            };
        sections.push(evidence);
    }
    let peaks = [0, 1, 2].map(|skill| {
        sections
            .iter()
            .map(|s| match skill {
                0 => s.density,
                1 => s.chord,
                _ => s.jack,
            })
            .fold(0.0_f64, f64::max)
    });
    let values: [f64; 3] =
        std::array::from_fn(|i| peaks[i] * config.skill_weights[i] / config.normalization);
    let skills = SkillComponents {
        density: values[0],
        chord: values[1],
        jack: values[2],
    };
    let star_rating = values.iter().map(|v| v * v).sum::<f64>().sqrt();
    Ok(Analysis {
        schema_version: 1,
        algorithm: "maniaforge-lane-strain-v1",
        objects: ordered.len(),
        star_rating,
        skills,
        column_strain: lane_state,
        contributions,
        sections,
    })
}

pub fn estimate(chart: &Chart, config: &DifficultyConfig) -> Result<DifficultyResult, String> {
    let analysis = analyze(chart, config)?;
    // Transparent local heuristic; no proprietary calibration or compatibility claim.
    let performance_points =
        analysis.star_rating.powf(2.0) * (1.0 + analysis.objects as f64 / 1500.0).ln_1p();
    let mut diagnostics = Vec::new();
    if analysis.objects == 0 {
        diagnostics.push("empty_chart".into());
    }
    if analysis.objects < 16 {
        diagnostics.push("sparse_chart_estimate".into());
    }
    Ok(DifficultyResult {
        schema_version: 1,
        algorithm: analysis.algorithm,
        pp_model: "maniaforge-local-pp-v1",
        object_count: analysis.objects,
        star_rating: analysis.star_rating,
        performance_points,
        skills: analysis.skills,
        lane_strain: analysis.column_strain,
        sections: analysis.sections,
        diagnostics,
    })
}

// Compatibility API retained for existing consumers.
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
pub fn calculate(chart: &Chart) -> Difficulty {
    let result = estimate(chart, &DifficultyConfig::default()).expect("default config is valid");
    Difficulty {
        star_rating: result.star_rating,
        pp: result.performance_points,
        jack: result.skills.jack,
        chordjack: result.skills.chord,
        stream: result.skills.density,
        jumpstream: result.skills.chord,
        handstream: result.skills.chord,
        tech: result.skills.jack,
        ln: 0.0,
        column_strain: result.lane_strain,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn chart(step: i64) -> Chart {
        let mut chart = Chart {
            keys: 4,
            ..Chart::default()
        };
        for i in 0..24 {
            chart.hit_objects.push(HitObject {
                time: i * step,
                end_time: i * step,
                column: (i % 4) as u8,
                is_hold: false,
            });
        }
        chart
    }
    #[test]
    fn attribution_is_stable_and_density_is_monotonic() {
        let cfg = DifficultyConfig::default();
        let fast = estimate(&chart(80), &cfg).unwrap();
        assert!(fast.star_rating > estimate(&chart(160), &cfg).unwrap().star_rating);
        assert_eq!(
            fast.sections
                .iter()
                .map(|s| s.note_indices.len())
                .sum::<usize>(),
            24
        );
        assert_eq!(
            serde_json::to_string(&fast).unwrap(),
            serde_json::to_string(&estimate(&chart(80), &cfg).unwrap()).unwrap()
        );
    }
    #[test]
    fn empty_and_malformed_chart_behavior_is_explicit() {
        let empty = estimate(
            &Chart {
                keys: 4,
                ..Chart::default()
            },
            &DifficultyConfig::default(),
        )
        .unwrap();
        assert_eq!(empty.star_rating, 0.0);
        assert!(empty.diagnostics.contains(&"empty_chart".into()));
        let mut bad = Chart {
            keys: 4,
            ..Chart::default()
        };
        bad.hit_objects.push(HitObject {
            time: 1,
            end_time: 1,
            column: 4,
            is_hold: false,
        });
        assert!(estimate(&bad, &DifficultyConfig::default()).is_err());
    }
}
