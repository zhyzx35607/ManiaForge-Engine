use mania_parser::{Chart, HitObject};
use serde::{Deserialize, Serialize};

pub const FEATURE_SCHEMA_VERSION: u8 = 1;
pub const CLASSIFICATION_SCHEMA_VERSION: u8 = 1;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Skill {
    Jack,
    Chordjack,
    Jumpstream,
    Handstream,
    Technical,
    SvGimmick,
    LnInverse,
    Stream,
    HandTransition,
    DensityIncrease,
    DensityDecrease,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Segment {
    pub start_time: i64,
    pub end_time: i64,
    pub skill: Skill,
    pub intensity: f64,
    pub confidence: f64,
    pub ambiguity: f64,
    pub scores: Vec<ClassScore>,
    pub evidence: Evidence,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ClassScore {
    pub skill: Skill,
    pub score: f64,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Evidence {
    /// Zero-based indices into the chart's time-sorted hit_objects array.
    pub note_indices: Vec<usize>,
    pub columns: Vec<u8>,
    pub intervals_ms: Vec<i64>,
    pub repeat_ratio: f64,
    pub notes_per_second: f64,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct LaneTransition {
    pub from: u8,
    pub to: u8,
    pub delta_ms: i64,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct HandAssignment {
    pub column: u8,
    pub hand: Hand,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Hand {
    Left,
    Right,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DensityWindow {
    pub start_time: i64,
    pub end_time: i64,
    pub note_count: usize,
    pub notes_per_second: f64,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct JackRun {
    pub column: u8,
    pub start_time: i64,
    pub end_time: i64,
    pub note_count: usize,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ChordSize {
    pub time: i64,
    pub size: usize,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct HoldInteraction {
    pub column: u8,
    pub start_time: i64,
    pub end_time: i64,
    pub overlapping_notes: usize,
    pub overlapping_holds: usize,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ChartFeatures {
    pub schema_version: u8,
    pub lane_transitions: Vec<LaneTransition>,
    pub hand_assignments: Vec<HandAssignment>,
    pub density_windows: Vec<DensityWindow>,
    pub jack_runs: Vec<JackRun>,
    pub chord_sizes: Vec<ChordSize>,
    pub hold_interactions: Vec<HoldInteraction>,
    pub finger_load: Vec<f64>,
    pub left_hand_load: f64,
    pub right_hand_load: f64,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Analysis {
    pub schema_version: u8,
    pub features: ChartFeatures,
    pub segments: Vec<Segment>,
    pub left_hand_load: f64,
    pub right_hand_load: f64,
    pub left_hand_balance: f64,
    pub right_hand_balance: f64,
    pub finger_load: Vec<f64>,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ClassifierConfig {
    pub window_ms: i64,
    pub jack_repeat_ratio: f64,
    pub minimum_jack_notes: usize,
    pub jumpstream_notes_per_second: f64,
    pub handstream_notes_per_second: f64,
    pub technical_repeat_ratio: f64,
    pub overlap: bool,
}
impl Default for ClassifierConfig {
    fn default() -> Self {
        Self {
            window_ms: 500,
            jack_repeat_ratio: 0.55,
            minimum_jack_notes: 4,
            jumpstream_notes_per_second: 8.0,
            handstream_notes_per_second: 12.0,
            technical_repeat_ratio: 0.35,
            overlap: false,
        }
    }
}
impl ClassifierConfig {
    pub fn validate(&self) -> Result<(), &'static str> {
        if self.window_ms <= 0 {
            return Err("window_ms must be positive");
        }
        for (name, value) in [
            ("jack_repeat_ratio", self.jack_repeat_ratio),
            ("technical_repeat_ratio", self.technical_repeat_ratio),
        ] {
            if !value.is_finite() || !(0.0..=1.0).contains(&value) {
                return Err("repeat ratios must be finite and in [0, 1]");
            }
            let _ = name;
        }
        if self.minimum_jack_notes < 2 {
            return Err("minimum_jack_notes must be at least 2");
        }
        if !self.jumpstream_notes_per_second.is_finite()
            || self.jumpstream_notes_per_second <= 0.0
            || !self.handstream_notes_per_second.is_finite()
            || self.handstream_notes_per_second <= 0.0
        {
            return Err("stream thresholds must be finite and positive");
        }
        Ok(())
    }
}

/// Extracts deterministic chart-wide features from a chart whose objects are time-sorted.
pub fn extract_features(chart: &Chart, window_ms: i64) -> ChartFeatures {
    let keys = usize::from(chart.keys.max(1));
    let midpoint = keys.div_ceil(2);
    let hand_assignments = (0..keys)
        .map(|column| HandAssignment {
            column: column as u8,
            hand: if column < midpoint {
                Hand::Left
            } else {
                Hand::Right
            },
        })
        .collect();
    let mut finger_load = vec![0.0; keys];
    let (mut left_hand_load, mut right_hand_load) = (0.0, 0.0);
    for o in &chart.hit_objects {
        let c = usize::from(o.column).min(keys - 1);
        let load = 1.0
            + if o.is_hold {
                (o.end_time.saturating_sub(o.time)).max(0) as f64 / 1000.0 * 0.25
            } else {
                0.0
            };
        finger_load[c] += load;
        if c < midpoint {
            left_hand_load += load
        } else {
            right_hand_load += load
        }
    }
    let lane_transitions = chart
        .hit_objects
        .windows(2)
        .map(|p| LaneTransition {
            from: p[0].column,
            to: p[1].column,
            delta_ms: p[1].time.saturating_sub(p[0].time),
        })
        .collect();
    let mut chord_sizes = Vec::new();
    let mut i = 0;
    while i < chart.hit_objects.len() {
        let mut j = i + 1;
        while j < chart.hit_objects.len() && chart.hit_objects[j].time == chart.hit_objects[i].time
        {
            j += 1;
        }
        if j - i > 1 {
            chord_sizes.push(ChordSize {
                time: chart.hit_objects[i].time,
                size: j - i,
            });
        }
        i = j;
    }
    let mut jack_runs = Vec::new();
    for column in 0..keys {
        let indices: Vec<_> = chart
            .hit_objects
            .iter()
            .enumerate()
            .filter(|(_, o)| usize::from(o.column) == column)
            .map(|(i, _)| i)
            .collect();
        let mut start = 0;
        while start < indices.len() {
            let mut end = start + 1;
            while end < indices.len()
                && chart.hit_objects[indices[end]]
                    .time
                    .saturating_sub(chart.hit_objects[indices[end - 1]].time)
                    <= window_ms.max(1)
            {
                end += 1;
            }
            if end - start >= 2 {
                jack_runs.push(JackRun {
                    column: column as u8,
                    start_time: chart.hit_objects[indices[start]].time,
                    end_time: chart.hit_objects[indices[end - 1]].time,
                    note_count: end - start,
                });
            }
            start = end;
        }
    }
    jack_runs.sort_by_key(|r| (r.start_time, r.column));
    let width = window_ms.max(1);
    let density_windows =
        if let (Some(first), Some(last)) = (chart.hit_objects.first(), chart.hit_objects.last()) {
            let mut start = first.time.div_euclid(width) * width;
            let mut cursor = 0;
            let mut out = Vec::new();
            while start <= last.time {
                let end = start.saturating_add(width);
                while cursor < chart.hit_objects.len() && chart.hit_objects[cursor].time < start {
                    cursor += 1;
                }
                let begin = cursor;
                while cursor < chart.hit_objects.len() && chart.hit_objects[cursor].time < end {
                    cursor += 1;
                }
                let count = cursor - begin;
                out.push(DensityWindow {
                    start_time: start.max(first.time),
                    end_time: end.min(last.time.saturating_add(1)),
                    note_count: count,
                    notes_per_second: count as f64 * 1000.0 / width as f64,
                });
                start = end;
            }
            out
        } else {
            Vec::new()
        };
    let hold_interactions = chart
        .hit_objects
        .iter()
        .filter(|h| h.is_hold)
        .map(|h| {
            let (mut notes, mut holds) = (0, 0);
            for o in &chart.hit_objects {
                if o.time >= h.time && o.time < h.end_time && o.time != h.time {
                    if o.is_hold {
                        holds += 1
                    } else {
                        notes += 1
                    }
                }
            }
            HoldInteraction {
                column: h.column,
                start_time: h.time,
                end_time: h.end_time,
                overlapping_notes: notes,
                overlapping_holds: holds,
            }
        })
        .collect();
    ChartFeatures {
        schema_version: FEATURE_SCHEMA_VERSION,
        lane_transitions,
        hand_assignments,
        density_windows,
        jack_runs,
        chord_sizes,
        hold_interactions,
        finger_load,
        left_hand_load,
        right_hand_load,
    }
}

pub fn classify_with_config(chart: &Chart, config: &ClassifierConfig) -> Analysis {
    let config = if config.validate().is_ok() {
        config.clone()
    } else {
        ClassifierConfig::default()
    };
    let features = extract_features(chart, config.window_ms);
    let keys = usize::from(chart.keys.max(1));
    let total = features.left_hand_load + features.right_hand_load;
    let (left_balance, right_balance) = if total > 0.0 {
        (
            features.left_hand_load / total,
            features.right_hand_load / total,
        )
    } else {
        (0.5, 0.5)
    };
    let mut segments = Vec::new();
    let mut starts = Vec::new();
    if !chart.hit_objects.is_empty() {
        let width = config.window_ms;
        let mut start = chart.hit_objects[0].time;
        let last = chart.hit_objects.last().unwrap().time;
        while start <= last {
            starts.push(start);
            let step = if config.overlap {
                (width / 2).max(1)
            } else {
                width
            };
            match start.checked_add(step) {
                Some(next) if next > start => start = next,
                _ => break,
            }
        }
    }
    let mut previous_density = None;
    for start in starts {
        let end = start.saturating_add(config.window_ms);
        let indices: Vec<usize> = chart
            .hit_objects
            .iter()
            .enumerate()
            .filter(|(_, o)| o.time >= start && o.time < end)
            .map(|(i, _)| i)
            .collect();
        if indices.is_empty() {
            continue;
        }
        let notes: Vec<&HitObject> = indices.iter().map(|&i| &chart.hit_objects[i]).collect();
        let mut counts = vec![0usize; keys];
        for o in &notes {
            counts[usize::from(o.column).min(keys - 1)] += 1;
        }
        let repeated = counts.iter().copied().max().unwrap_or(0) as f64 / notes.len() as f64;
        let nps = notes.len() as f64 * 1000.0 / config.window_ms as f64;
        let chorded = notes.windows(2).any(|p| p[0].time == p[1].time);
        let holds = notes.iter().filter(|o| o.is_hold).count();
        let sv = chart
            .timing_points
            .iter()
            .any(|p| p.time >= start as f64 && p.time < end as f64 && p.sv().is_some());
        let max_lane = counts.iter().copied().max().unwrap_or(0);
        let mut scored = vec![
            (
                Skill::Jack,
                if notes.len() >= config.minimum_jack_notes && max_lane >= 2 {
                    (repeated - config.jack_repeat_ratio).max(0.0) * 2.0
                } else {
                    0.0
                },
            ),
            (
                Skill::Chordjack,
                if chorded { 0.65 + repeated * 0.35 } else { 0.0 },
            ),
            (
                Skill::Jumpstream,
                (nps / config.jumpstream_notes_per_second).min(1.0) * (1.0 - repeated).max(0.0),
            ),
            (
                Skill::Handstream,
                (nps / config.handstream_notes_per_second).min(1.0) * (1.0 - repeated).max(0.0),
            ),
            (
                Skill::Technical,
                if repeated >= config.technical_repeat_ratio {
                    0.55
                } else {
                    0.25
                },
            ),
            (Skill::SvGimmick, if sv { 1.0 } else { 0.0 }),
            (
                Skill::LnInverse,
                if holds * 2 >= notes.len() { 1.0 } else { 0.0 },
            ),
            (
                Skill::Stream,
                if nps >= config.jumpstream_notes_per_second && repeated < 0.5 {
                    0.6
                } else {
                    0.0
                },
            ),
            (
                Skill::HandTransition,
                if notes.windows(2).any(|p| {
                    usize::from(p[0].column) < keys.div_ceil(2)
                        && usize::from(p[1].column) >= keys.div_ceil(2)
                        || usize::from(p[0].column) >= keys.div_ceil(2)
                            && usize::from(p[1].column) < keys.div_ceil(2)
                }) {
                    0.6
                } else {
                    0.0
                },
            ),
        ];
        if let Some(old) = previous_density {
            if nps > old * 1.5 {
                scored.push((Skill::DensityIncrease, 0.6))
            } else if nps * 1.5 < old {
                scored.push((Skill::DensityDecrease, 0.6))
            }
        }
        previous_density = Some(nps);
        scored.sort_by(|a, b| {
            b.1.total_cmp(&a.1)
                .then_with(|| skill_order(a.0).cmp(&skill_order(b.0)))
        });
        let (skill, best) = scored[0];
        let second = scored.get(1).map(|x| x.1).unwrap_or(0.0);
        let confidence = if best <= 0.0 {
            0.0
        } else {
            ((best - second) / best).clamp(0.0, 1.0)
        };
        let columns = (0..keys)
            .filter(|&c| counts[c] > 0)
            .map(|c| c as u8)
            .collect();
        let intervals_ms = notes
            .windows(2)
            .map(|p| p[1].time.saturating_sub(p[0].time))
            .collect();
        segments.push(Segment {
            start_time: start,
            end_time: end,
            skill,
            intensity: nps * (1.0 + repeated),
            confidence,
            ambiguity: 1.0 - confidence,
            scores: scored
                .into_iter()
                .map(|(skill, score)| ClassScore { skill, score })
                .collect(),
            evidence: Evidence {
                note_indices: indices,
                columns,
                intervals_ms,
                repeat_ratio: repeated,
                notes_per_second: nps,
            },
        });
    }
    Analysis {
        schema_version: CLASSIFICATION_SCHEMA_VERSION,
        left_hand_load: features.left_hand_load,
        right_hand_load: features.right_hand_load,
        left_hand_balance: left_balance,
        right_hand_balance: right_balance,
        finger_load: features.finger_load.clone(),
        features,
        segments,
    }
}
fn skill_order(s: Skill) -> u8 {
    match s {
        Skill::Jack => 0,
        Skill::Chordjack => 1,
        Skill::Jumpstream => 2,
        Skill::Handstream => 3,
        Skill::Technical => 4,
        Skill::SvGimmick => 5,
        Skill::LnInverse => 6,
        Skill::Stream => 7,
        Skill::HandTransition => 8,
        Skill::DensityIncrease => 9,
        Skill::DensityDecrease => 10,
    }
}
pub fn classify(chart: &Chart, window_ms: i64) -> Analysis {
    classify_with_config(
        chart,
        &ClassifierConfig {
            window_ms,
            ..ClassifierConfig::default()
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn overlapping_windows_keep_stable_note_evidence_and_boundary_exclusive_end() {
        let c=mania_parser::parse("osu file format v14\n[General]\nMode:3\n[Difficulty]\nCircleSize:4\n[HitObjects]\n64,192,0,1,0\n64,192,100,1,0\n64,192,200,1,0\n64,192,300,1,0\n192,192,500,1,0").unwrap();
        let cfg = ClassifierConfig {
            overlap: true,
            ..ClassifierConfig::default()
        };
        let a = classify_with_config(&c, &cfg);
        assert_eq!(a.segments[0].skill, Skill::Jack);
        assert_eq!(a.segments[0].evidence.note_indices, vec![0, 1, 2, 3]);
        assert!(a
            .segments
            .iter()
            .any(|s| s.evidence.note_indices == vec![4]));
        assert!(a.segments.windows(2).any(|w| w[0]
            .evidence
            .note_indices
            .iter()
            .any(|index| w[1].evidence.note_indices.contains(index))));
    }
    #[test]
    fn validation_and_empty_chart_are_safe() {
        let c = ClassifierConfig {
            window_ms: 0,
            ..ClassifierConfig::default()
        };
        assert!(c.validate().is_err());
        let empty = Chart {
            keys: 4,
            ..Chart::default()
        };
        assert!(classify(&empty, 500).segments.is_empty());
    }
}
