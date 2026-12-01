//! Deterministic, constraint-driven synthetic osu!mania chart generation.
use mania_difficulty::{analyze, DifficultyConfig};
use mania_parser::{Chart, HitObject, Metadata, TimingPoint as ChartTimingPoint};
use mania_timing::{TimingMap, TimingPoint};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct GenerationConfig {
    pub lanes: u8,
    pub seed: u64,
    pub beats: u32,
    pub subdivision: u8,
    pub start_beat: f64,
    pub timing: Vec<TimingPoint>,
    pub target_notes_per_beat: f64,
    pub max_notes_per_beat: u8,
    pub max_chord_size: u8,
    pub hold_policy: HoldPolicy,
    pub minimum_spacing_ms: u32,
    pub max_repeated_lane: u8,
    pub transition_bias: f64,
    pub sections: Vec<SectionConstraint>,
    pub target_difficulty: Option<DifficultyRange>,
    pub max_iterations: u8,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum HoldPolicy {
    None,
    Optional,
    Required,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct SectionConstraint {
    pub start_beat: u32,
    pub end_beat: u32,
    pub notes_per_beat: f64,
    pub max_chord_size: u8,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq)]
pub struct DifficultyRange {
    pub min: f64,
    pub max: f64,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct GenerationReport {
    pub seed: u64,
    pub iterations: u8,
    pub difficulty: f64,
    pub target_reached: bool,
    pub diagnostics: Vec<InfeasibilityDiagnostic>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct InfeasibilityDiagnostic {
    pub code: String,
    pub message: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct GeneratedChart {
    pub chart: Chart,
    pub report: GenerationReport,
}

impl GenerationConfig {
    pub fn validate(&self) -> Result<TimingMap, String> {
        if !(1..=18).contains(&self.lanes) {
            return Err("lanes must be between 1 and 18".into());
        }
        if self.beats == 0 || self.subdivision == 0 || !self.start_beat.is_finite() {
            return Err("beats and subdivision must be positive and start_beat finite".into());
        }
        if self.max_notes_per_beat == 0 || self.max_notes_per_beat > self.lanes {
            return Err("max_notes_per_beat must be in 1..=lanes".into());
        }
        if self.max_chord_size == 0
            || self.max_chord_size > self.lanes
            || self.max_chord_size > self.max_notes_per_beat
        {
            return Err("max_chord_size must fit lane and per-beat limits".into());
        }
        if !self.target_notes_per_beat.is_finite()
            || self.target_notes_per_beat < 0.0
            || self.target_notes_per_beat > f64::from(self.max_notes_per_beat)
        {
            return Err("target density must be finite and fit the per-beat limit".into());
        }
        if !self.transition_bias.is_finite() || !(0.0..=1.0).contains(&self.transition_bias) {
            return Err("transition_bias must be between zero and one".into());
        }
        if self.max_repeated_lane == 0 {
            return Err("max_repeated_lane must be positive".into());
        }
        if self.max_iterations == 0 {
            return Err("max_iterations must be positive".into());
        }
        for section in &self.sections {
            if section.start_beat >= section.end_beat
                || section.end_beat > self.beats
                || !section.notes_per_beat.is_finite()
                || section.notes_per_beat < 0.0
                || section.notes_per_beat > f64::from(self.max_notes_per_beat)
                || section.max_chord_size == 0
                || section.max_chord_size > self.max_chord_size
            {
                return Err(
                    "section constraints must have valid beat bounds, density, and chord cap"
                        .into(),
                );
            }
        }
        let mut sections = self.sections.clone();
        sections.sort_by_key(|s| s.start_beat);
        if sections.windows(2).any(|w| w[0].end_beat > w[1].start_beat) {
            return Err("section constraints cannot overlap".into());
        }
        if let Some(range) = self.target_difficulty {
            if !range.min.is_finite()
                || !range.max.is_finite()
                || range.min < 0.0
                || range.min > range.max
            {
                return Err("difficulty target must be a valid nonnegative range".into());
            }
        }
        TimingMap::build(&self.timing).map_err(|e| e.to_string())
    }
}

pub fn generate(config: &GenerationConfig) -> Result<GeneratedChart, String> {
    let timing = config.validate()?;
    let mut best: Option<(Chart, f64)> = None;
    let target = config.target_difficulty;
    let mut diagnostics = Vec::new();
    let iterations = if target.is_some() {
        config.max_iterations
    } else {
        1
    };
    for iteration in 0..iterations {
        let chart = generate_once(config, &timing, iteration);
        let rating = analyze(&chart, &DifficultyConfig::default())?.star_rating;
        if best.as_ref().is_none_or(|(_, score)| {
            target.is_some_and(|r| (rating - midpoint(r)).abs() < (*score - midpoint(r)).abs())
        }) {
            best = Some((chart.clone(), rating));
        }
        if target.is_some_and(|r| (r.min..=r.max).contains(&rating)) {
            return Ok(GeneratedChart {
                chart,
                report: GenerationReport {
                    seed: config.seed,
                    iterations: iteration + 1,
                    difficulty: rating,
                    target_reached: true,
                    diagnostics,
                },
            });
        }
    }
    let (chart, rating) = best.expect("at least one generation iteration");
    if let Some(range) = target {
        diagnostics.push(InfeasibilityDiagnostic { code: "difficulty_target_unreached".into(), message: format!("best difficulty {rating:.6} is outside requested range [{:.6}, {:.6}] after {iterations} iterations", range.min, range.max) });
    }
    Ok(GeneratedChart {
        chart,
        report: GenerationReport {
            seed: config.seed,
            iterations,
            difficulty: rating,
            target_reached: target.is_none(),
            diagnostics,
        },
    })
}

fn midpoint(range: DifficultyRange) -> f64 {
    range.min + (range.max - range.min) / 2.0
}

fn generate_once(config: &GenerationConfig, timing: &TimingMap, iteration: u8) -> Chart {
    let mut rng = Rng(config
        .seed
        .wrapping_add(u64::from(iteration).wrapping_mul(0x9e3779b97f4a7c15)));
    let count = (f64::from(config.beats) * config.target_notes_per_beat).round() as usize;
    let slots = (u64::from(config.beats) * u64::from(config.subdivision)) as usize;
    let mut notes = Vec::new();
    let mut slot_counts = vec![0_u8; config.beats as usize];
    let mut last_lane = None;
    let mut repeats = 0_u8;
    for n in 0..count {
        if slots == 0 {
            break;
        }
        let slot = (n * slots / count.max(1) + rng.index((slots / count.max(1)).max(1))) % slots;
        let beat_index = slot / usize::from(config.subdivision);
        let section = config
            .sections
            .iter()
            .find(|s| (s.start_beat as usize..s.end_beat as usize).contains(&beat_index));
        let local_density = section.map_or(config.target_notes_per_beat, |s| s.notes_per_beat);
        if local_density == 0.0 {
            continue;
        }
        let max_chord = section
            .map_or(config.max_chord_size, |s| s.max_chord_size)
            .min(
                config
                    .max_notes_per_beat
                    .saturating_sub(slot_counts[beat_index]),
            );
        if max_chord == 0 || slot_counts[beat_index] >= config.max_notes_per_beat {
            continue;
        }
        let chord = if config.max_chord_size > 1 && max_chord > 1 && rng.unit() > 0.8 {
            2
        } else {
            1
        };
        let beat = config.start_beat + slot as f64 / f64::from(config.subdivision);
        let time = timing.beat_to_time(beat).unwrap_or(0.0).round() as i64;
        let mut candidates: Vec<u8> = (0..config.lanes).collect();
        candidates.sort_by_key(|lane| {
            let repeat_penalty = if Some(*lane) == last_lane { u8::MAX } else { 0 };
            let transition_penalty = if last_lane.is_some_and(|prev| prev.abs_diff(*lane) <= 1) {
                (config.transition_bias * 100.0) as u8
            } else {
                0
            };
            (
                repeat_penalty.saturating_add(transition_penalty),
                rng.next(),
            )
        });
        let chosen: Vec<u8> = candidates
            .into_iter()
            .take(usize::from(chord.min(max_chord)))
            .collect();
        for lane in chosen {
            if notes.iter().any(|n: &HitObject| {
                n.column == lane && n.time.abs_diff(time) < u64::from(config.minimum_spacing_ms)
            }) {
                continue;
            }
            if Some(lane) == last_lane {
                repeats = repeats.saturating_add(1);
            } else {
                repeats = 0;
            }
            let repeated_limit = repeats >= config.max_repeated_lane;
            let hold = match config.hold_policy {
                HoldPolicy::None => false,
                HoldPolicy::Optional => rng.unit() < 0.12,
                HoldPolicy::Required => true,
            };
            let beat_len = timing
                .segments()
                .iter()
                .rev()
                .find(|s| s.start_time_ms <= time as f64)
                .unwrap_or(&timing.segments()[0])
                .beat_length_ms;
            let end_time = if hold && !repeated_limit {
                time.saturating_add((beat_len / 2.0).round() as i64)
            } else {
                time
            };
            notes.push(HitObject {
                time,
                end_time,
                column: lane,
                is_hold: end_time > time,
            });
            last_lane = Some(lane);
            slot_counts[beat_index] = slot_counts[beat_index].saturating_add(1);
        }
    }
    notes.sort_by_key(|n| (n.time, n.column));
    Chart {
        version: 14,
        keys: config.lanes,
        metadata: Metadata {
            title: "Synthetic Mania Chart".into(),
            artist: "ManiaForge".into(),
            creator: "ManiaForge".into(),
            version: format!("seed-{}", config.seed),
            source: String::new(),
        },
        timing_points: timing
            .segments()
            .iter()
            .map(|s| ChartTimingPoint {
                time: s.start_time_ms,
                beat_length: s.beat_length_ms,
                uninherited: true,
            })
            .collect(),
        hit_objects: notes,
        warnings: Vec::new(),
    }
}

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e3779b97f4a7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d049bb133111eb);
        z ^ (z >> 31)
    }
    fn unit(&mut self) -> f64 {
        (self.next() >> 11) as f64 / ((1_u64 << 53) as f64)
    }
    fn index(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn config() -> GenerationConfig {
        GenerationConfig {
            lanes: 4,
            seed: 91,
            beats: 16,
            subdivision: 4,
            start_beat: 0.0,
            timing: vec![TimingPoint::Tempo {
                time_ms: 0.0,
                beat_length_ms: 500.0,
            }],
            target_notes_per_beat: 1.0,
            max_notes_per_beat: 2,
            max_chord_size: 2,
            hold_policy: HoldPolicy::Optional,
            minimum_spacing_ms: 50,
            max_repeated_lane: 2,
            transition_bias: 0.4,
            sections: vec![],
            target_difficulty: None,
            max_iterations: 4,
        }
    }
    #[test]
    fn deterministic_chart_respects_config_and_reports_difficulty() {
        let a = generate(&config()).unwrap();
        let b = generate(&config()).unwrap();
        assert_eq!(
            serde_json::to_vec(&a).unwrap(),
            serde_json::to_vec(&b).unwrap()
        );
        assert!(a
            .chart
            .hit_objects
            .iter()
            .all(|n| n.column < 4 && n.end_time >= n.time));
        assert!(a
            .chart
            .hit_objects
            .windows(2)
            .all(|w| (w[0].time, w[0].column) <= (w[1].time, w[1].column)));
        assert!(a.report.difficulty.is_finite());
    }
    #[test]
    fn unreachable_difficulty_has_structured_diagnostic() {
        let mut cfg = config();
        cfg.target_difficulty = Some(DifficultyRange {
            min: 100.0,
            max: 101.0,
        });
        let result = generate(&cfg).unwrap();
        assert!(!result.report.target_reached);
        assert_eq!(
            result.report.diagnostics[0].code,
            "difficulty_target_unreached"
        );
    }
}
