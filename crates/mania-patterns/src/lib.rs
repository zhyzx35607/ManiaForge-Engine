use mania_parser::Chart;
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
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Segment {
    pub start_time: i64,
    pub end_time: i64,
    pub skill: Skill,
    pub intensity: f64,
    pub confidence: f64,
    pub ambiguity: f64,
    pub scores: Vec<ClassScore>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ClassScore {
    pub skill: Skill,
    pub score: f64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct LaneTransition {
    pub from: u8,
    pub to: u8,
    pub delta_ms: i64,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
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
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct DensityWindow {
    pub start_time: i64,
    pub end_time: i64,
    pub note_count: usize,
    pub notes_per_second: f64,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct JackRun {
    pub column: u8,
    pub start_time: i64,
    pub end_time: i64,
    pub note_count: usize,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ChordSize {
    pub time: i64,
    pub size: usize,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct HoldInteraction {
    pub column: u8,
    pub start_time: i64,
    pub end_time: i64,
    pub overlapping_notes: usize,
    pub overlapping_holds: usize,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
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

#[derive(Clone, Debug, Serialize, Deserialize)]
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

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ClassifierConfig {
    pub window_ms: i64,
    pub jack_repeat_ratio: f64,
    pub minimum_jack_notes: usize,
    pub jumpstream_notes_per_second: f64,
    pub handstream_notes_per_second: f64,
    pub technical_repeat_ratio: f64,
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
        }
    }
}

/// Extracts deterministic, chart-wide timing, lane, density, chord and hold features.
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
        let duration = if o.is_hold {
            (o.end_time - o.time).max(0) as f64 / 1000.0
        } else {
            0.0
        };
        let load = 1.0 + duration.min(4.0) * 0.25;
        finger_load[c] += load;
        if c < midpoint {
            left_hand_load += load;
        } else {
            right_hand_load += load;
        }
    }
    let mut lane_transitions = Vec::new();
    for pair in chart.hit_objects.windows(2) {
        lane_transitions.push(LaneTransition {
            from: pair[0].column,
            to: pair[1].column,
            delta_ms: pair[1].time.saturating_sub(pair[0].time),
        });
    }
    let mut chords = Vec::new();
    let mut i = 0;
    while i < chart.hit_objects.len() {
        let mut j = i + 1;
        while j < chart.hit_objects.len() && chart.hit_objects[j].time == chart.hit_objects[i].time
        {
            j += 1;
        }
        if j - i > 1 {
            chords.push(ChordSize {
                time: chart.hit_objects[i].time,
                size: j - i,
            });
        }
        i = j;
    }
    let mut jack_runs = Vec::new();
    let mut i = 0;
    while i < chart.hit_objects.len() {
        let mut j = i + 1;
        while j < chart.hit_objects.len()
            && chart.hit_objects[j].column == chart.hit_objects[i].column
        {
            j += 1;
        }
        if j - i >= 2 {
            jack_runs.push(JackRun {
                column: chart.hit_objects[i].column,
                start_time: chart.hit_objects[i].time,
                end_time: chart.hit_objects[j - 1].time,
                note_count: j - i,
            });
        }
        i = j;
    }
    let width = window_ms.max(1);
    let density_windows =
        if let (Some(first), Some(last)) = (chart.hit_objects.first(), chart.hit_objects.last()) {
            let mut start = first.time.div_euclid(width) * width;
            let mut out = Vec::new();
            let mut cursor = 0;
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
        .enumerate()
        .filter(|(_, h)| h.is_hold)
        .map(|(_, h)| {
            let begin = chart.hit_objects.partition_point(|o| o.time <= h.time);
            let end = chart.hit_objects.partition_point(|o| o.time < h.end_time);
            let (mut overlapping_notes, mut overlapping_holds) = (0, 0);
            for o in &chart.hit_objects[begin..end] {
                if o.is_hold {
                    overlapping_holds += 1;
                } else {
                    overlapping_notes += 1;
                }
            }
            HoldInteraction {
                column: h.column,
                start_time: h.time,
                end_time: h.end_time,
                overlapping_notes,
                overlapping_holds,
            }
        })
        .collect();
    ChartFeatures {
        schema_version: FEATURE_SCHEMA_VERSION,
        lane_transitions,
        hand_assignments,
        density_windows,
        jack_runs,
        chord_sizes: chords,
        hold_interactions,
        finger_load,
        left_hand_load,
        right_hand_load,
    }
}

pub fn classify_with_config(chart: &Chart, config: &ClassifierConfig) -> Analysis {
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
    let mut note_cursor = 0;
    for window in &features.density_windows {
        while note_cursor < chart.hit_objects.len()
            && chart.hit_objects[note_cursor].time < window.start_time
        {
            note_cursor += 1;
        }
        let begin = note_cursor;
        while note_cursor < chart.hit_objects.len()
            && chart.hit_objects[note_cursor].time < window.end_time
        {
            note_cursor += 1;
        }
        let notes = &chart.hit_objects[begin..note_cursor];
        if notes.is_empty() {
            continue;
        }
        let mut counts = vec![0usize; keys];
        let holds = notes.iter().filter(|o| o.is_hold).count();
        for o in notes {
            counts[usize::from(o.column).min(keys - 1)] += 1;
        }
        let repeated = counts.iter().copied().max().unwrap_or(0) as f64 / notes.len() as f64;
        let chorded = notes.windows(2).any(|p| p[0].time == p[1].time);
        let sv = chart.timing_points.iter().any(|p| {
            p.time >= window.start_time as f64
                && p.time < window.end_time as f64
                && p.sv().is_some()
        });
        let mut scores = vec![
            (
                Skill::Jack,
                if notes.len() >= config.minimum_jack_notes {
                    (repeated - config.jack_repeat_ratio).max(0.0) * 2.0
                } else {
                    0.0
                },
            ),
            (
                Skill::Chordjack,
                if chorded {
                    0.65 + (repeated * 0.35)
                } else {
                    0.0
                },
            ),
            (
                Skill::Jumpstream,
                (window.notes_per_second / config.jumpstream_notes_per_second).min(1.0)
                    * (1.0 - repeated).max(0.0),
            ),
            (
                Skill::Handstream,
                (window.notes_per_second / config.handstream_notes_per_second).min(1.0)
                    * (1.0 - repeated).max(0.0),
            ),
            (
                Skill::Technical,
                if repeated >= config.technical_repeat_ratio {
                    if notes.len() >= config.minimum_jack_notes
                        && repeated >= config.jack_repeat_ratio
                    {
                        0.25
                    } else {
                        0.55
                    }
                } else {
                    0.25
                },
            ),
            (Skill::SvGimmick, if sv { 1.0 } else { 0.0 }),
            (
                Skill::LnInverse,
                if holds * 2 >= notes.len() { 1.0 } else { 0.0 },
            ),
        ];
        scores.sort_by(|a, b| {
            b.1.total_cmp(&a.1)
                .then_with(|| skill_order(a.0).cmp(&skill_order(b.0)))
        });
        let best = scores.first().map(|x| x.1).unwrap_or(0.0);
        let second = scores.get(1).map(|x| x.1).unwrap_or(0.0);
        let confidence = if best == 0.0 {
            0.0
        } else {
            ((best - second) / best).clamp(0.0, 1.0)
        };
        let skill = scores.first().map(|x| x.0).unwrap_or(Skill::Technical);
        segments.push(Segment {
            start_time: window.start_time,
            end_time: window.end_time,
            skill,
            intensity: window.notes_per_second * (1.0 + repeated),
            confidence,
            ambiguity: 1.0 - confidence,
            scores: scores
                .into_iter()
                .map(|(skill, score)| ClassScore { skill, score })
                .collect(),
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
fn skill_order(skill: Skill) -> u8 {
    match skill {
        Skill::Jack => 0,
        Skill::Chordjack => 1,
        Skill::Jumpstream => 2,
        Skill::Handstream => 3,
        Skill::Technical => 4,
        Skill::SvGimmick => 5,
        Skill::LnInverse => 6,
    }
}

/// Compatibility wrapper for the original API.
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
    fn extracts_patterns_and_classifies_deterministically() {
        let chart = mania_parser::parse("[General]\nMode:3\n[Difficulty]\nCircleSize:4\n[HitObjects]\n64,192,0,1,0\n64,192,100,1,0\n64,192,200,1,0\n64,192,300,1,0\n448,192,400,1,0").unwrap();
        let result = classify(&chart, 500);
        assert_eq!(result.segments[0].skill, Skill::Jack);
        assert!(result.segments[0].confidence > 0.0);
        assert_eq!(result.features.jack_runs[0].note_count, 4);
        assert_eq!(result.features.lane_transitions.len(), 4);
        assert!(result.left_hand_load > result.right_hand_load);
    }
    #[test]
    fn hold_interactions_and_empty_charts_are_safe() {
        let chart = mania_parser::parse("[General]\nMode:3\n[Difficulty]\nCircleSize:4\n[HitObjects]\n64,192,0,128,0,500:0:0:0:0:\n192,192,100,1,0").unwrap();
        assert_eq!(
            extract_features(&chart, 250).hold_interactions[0].overlapping_notes,
            1
        );
        let empty = Chart {
            keys: 4,
            ..Chart::default()
        };
        assert!(classify(&empty, 500).segments.is_empty());
    }
}
