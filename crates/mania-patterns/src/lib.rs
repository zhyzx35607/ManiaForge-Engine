use mania_parser::{Chart, HitObject};
use serde::{Deserialize, Serialize};

pub const FEATURE_SCHEMA_VERSION: u8 = 2;
pub const CLASSIFICATION_SCHEMA_VERSION: u8 = 2;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum PatternKind {
    Tap,
    Stream,
    Handstream,
    Jack,
    Staircase,
    Roll,
    ChordTransition,
    Chord,
    HandTransition,
    Mixed,
    TechnicalTransition,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PatternFeatures {
    pub density_notes_per_second: f64,
    pub mean_spacing_ms: f64,
    pub lane_transitions: usize,
    pub duration_ms: i64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Pattern {
    pub kind: PatternKind,
    /// Half-open indices into the time-sorted source hit_objects array.
    pub event_range: [usize; 2],
    pub start_time: i64,
    pub end_time: i64,
    pub confidence: f64,
    /// Human-readable rule that produced the confidence value.
    pub confidence_explanation: String,
    pub features: PatternFeatures,
}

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
    Trill,
    HandAlternation,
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
    pub alternation_ratio: f64,
    pub distinct_lanes: usize,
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
/// Lane- and timing-aware representation of one source chart event.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ChartEventFeature {
    pub event_index: usize,
    pub time: i64,
    pub end_time: i64,
    pub lane: u8,
    pub hand: Hand,
    pub is_hold: bool,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ChartFeatures {
    pub schema_version: u8,
    pub events: Vec<ChartEventFeature>,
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
    pub patterns: Vec<Pattern>,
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
    pub staircase_max_lane_step: u8,
    pub roll_min_lane_transitions: usize,
    pub chord_transition_max_spacing_ms: i64,
    /// Optional explicit hand per lane. Unspecified lanes use the default left/right split.
    pub lane_hands: Vec<Hand>,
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
            staircase_max_lane_step: 1,
            roll_min_lane_transitions: 3,
            chord_transition_max_spacing_ms: 100,
            lane_hands: Vec::new(),
        }
    }
}
fn lane_hand(column: usize, keys: usize, explicit: &[Hand]) -> Hand {
    explicit.get(column).copied().unwrap_or_else(|| {
        if column < keys.div_ceil(2) {
            Hand::Left
        } else {
            Hand::Right
        }
    })
}
impl ClassifierConfig {
    pub fn validate(&self) -> Result<(), &'static str> {
        if self.window_ms <= 0 {
            return Err("window_ms must be positive");
        }
        for value in [self.jack_repeat_ratio, self.technical_repeat_ratio] {
            if !value.is_finite() || !(0.0..=1.0).contains(&value) {
                return Err("repeat ratios must be finite and in [0, 1]");
            }
        }
        if self.minimum_jack_notes < 2 {
            return Err("minimum_jack_notes must be at least 2");
        }
        if self.staircase_max_lane_step == 0
            || self.roll_min_lane_transitions == 0
            || self.chord_transition_max_spacing_ms <= 0
        {
            return Err(
                "lane distance, roll transition, and chord spacing thresholds must be positive",
            );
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

    pub fn validate_for_lanes(&self, lane_count: usize) -> Result<(), &'static str> {
        self.validate()?;
        if lane_count == 0 || lane_count > usize::from(u8::MAX) + 1 {
            return Err("lane count must be between 1 and 256");
        }
        if self.lane_hands.len() > lane_count {
            return Err("lane_hands cannot contain more entries than the chart lane count");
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
    let events = chart
        .hit_objects
        .iter()
        .enumerate()
        .map(|(event_index, event)| ChartEventFeature {
            event_index,
            time: event.time,
            end_time: event.end_time,
            lane: event.column,
            hand: lane_hand(usize::from(event.column).min(keys - 1), keys, &[]),
            is_hold: event.is_hold,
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
    let mut hold_interactions = Vec::new();
    for (i, h) in chart
        .hit_objects
        .iter()
        .enumerate()
        .filter(|(_, h)| h.is_hold)
    {
        let mut notes = 0;
        let mut holds = 0;
        for o in chart.hit_objects[i + 1..]
            .iter()
            .take_while(|o| o.time < h.end_time)
        {
            if o.is_hold {
                holds += 1
            } else {
                notes += 1
            }
        }
        hold_interactions.push(HoldInteraction {
            column: h.column,
            start_time: h.time,
            end_time: h.end_time,
            overlapping_notes: notes,
            overlapping_holds: holds,
        });
    }
    ChartFeatures {
        schema_version: FEATURE_SCHEMA_VERSION,
        events,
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
    classify_with_config_checked(chart, config).unwrap_or_else(|_| {
        classify_with_config_checked(chart, &ClassifierConfig::default())
            .expect("default classifier config is valid")
    })
}

/// Classifies a chart after validating all thresholds and lane-hand assignments.
pub fn classify_with_config_checked(
    chart: &Chart,
    config: &ClassifierConfig,
) -> Result<Analysis, &'static str> {
    config.validate_for_lanes(usize::from(chart.keys.max(1)))?;
    let mut features = extract_features(chart, config.window_ms);
    for assignment in &mut features.hand_assignments {
        assignment.hand = lane_hand(
            usize::from(assignment.column),
            usize::from(chart.keys.max(1)),
            &config.lane_hands,
        );
    }
    for event in &mut features.events {
        event.hand = lane_hand(
            usize::from(event.lane).min(usize::from(chart.keys.max(1)) - 1),
            usize::from(chart.keys.max(1)),
            &config.lane_hands,
        );
    }
    let keys = usize::from(chart.keys.max(1));
    let (left_load, right_load) = chart.hit_objects.iter().fold((0.0, 0.0), |(l, r), o| {
        let c = usize::from(o.column).min(keys - 1);
        let load = 1.0
            + if o.is_hold {
                o.end_time.saturating_sub(o.time).max(0) as f64 / 4000.0
            } else {
                0.0
            };
        if lane_hand(c, keys, &config.lane_hands) == Hand::Left {
            (l + load, r)
        } else {
            (l, r + load)
        }
    });
    let total = left_load + right_load;
    let (left_balance, right_balance) = if total > 0.0 {
        (left_load / total, right_load / total)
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
        let distinct_lanes = counts.iter().filter(|&&n| n > 0).count();
        let alternation_ratio = if notes.len() > 1 {
            notes
                .windows(2)
                .filter(|p| p[0].column != p[1].column)
                .count() as f64
                / (notes.len() - 1) as f64
        } else {
            0.0
        };
        let two_lane_trill = distinct_lanes == 2 && notes.len() >= 4 && alternation_ratio >= 0.8;
        let hand_alternation = notes.len() >= 4 && {
            let hands: Vec<_> = notes
                .iter()
                .map(|o| {
                    lane_hand(
                        usize::from(o.column).min(keys - 1),
                        keys,
                        &config.lane_hands,
                    )
                })
                .collect();
            hands.windows(2).filter(|p| p[0] != p[1]).count() as f64 / (hands.len() - 1) as f64
                >= 0.75
        };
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
                    (repeated - config.jack_repeat_ratio).max(0.0) * 3.0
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
            (
                Skill::Trill,
                if two_lane_trill {
                    0.7 + alternation_ratio * 0.3
                } else {
                    0.0
                },
            ),
            (
                Skill::HandAlternation,
                if hand_alternation {
                    0.65 + alternation_ratio * 0.35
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
                alternation_ratio,
                distinct_lanes,
            },
        });
    }
    let patterns = detect_patterns(chart, config);
    Ok(Analysis {
        schema_version: CLASSIFICATION_SCHEMA_VERSION,
        left_hand_load: features.left_hand_load,
        right_hand_load: features.right_hand_load,
        left_hand_balance: left_balance,
        right_hand_balance: right_balance,
        finger_load: features.finger_load.clone(),
        features,
        segments,
        patterns,
    })
}

fn detect_patterns(chart: &Chart, config: &ClassifierConfig) -> Vec<Pattern> {
    let objects = &chart.hit_objects;
    let mut patterns = Vec::new();
    let mut i = 0;
    while i < objects.len() {
        let mut j = i + 1;
        let mut transitions = 0usize;
        let mut same_lane = true;
        let mut staircase = true;
        let mut chord_transition = false;
        let mut all_gaps_short = true;
        let mut hand_transitions = 0usize;
        let mut repeated_lane = false;
        let mut contains_chord = false;
        let mut jack_end = i + 1;
        while jack_end < objects.len()
            && objects[jack_end].column == objects[i].column
            && objects[jack_end]
                .time
                .saturating_sub(objects[jack_end - 1].time)
                <= config.window_ms
            && objects[jack_end].time.saturating_sub(objects[i].time) <= config.window_ms
        {
            jack_end += 1;
        }
        if jack_end - i >= config.minimum_jack_notes {
            let count = jack_end - i;
            let duration = objects[jack_end - 1].time.saturating_sub(objects[i].time);
            let spacing = duration as f64 / (count - 1) as f64;
            let density = if duration > 0 {
                count as f64 * 1000.0 / duration as f64
            } else {
                0.0
            };
            patterns.push(Pattern {
                kind: PatternKind::Jack,
                event_range: [i, jack_end],
                start_time: objects[i].time,
                end_time: objects[jack_end - 1].time,
                confidence: count as f64 / (count as f64 + 1.0),
                confidence_explanation: format!(
                    "{} consecutive notes share one lane; confidence is n/(n+1)",
                    count
                ),
                features: PatternFeatures {
                    density_notes_per_second: density,
                    mean_spacing_ms: spacing,
                    lane_transitions: 0,
                    duration_ms: duration,
                },
            });
        }
        let mut stair_end = i + 1;
        while stair_end < objects.len()
            && objects[stair_end]
                .time
                .saturating_sub(objects[stair_end - 1].time)
                <= config.chord_transition_max_spacing_ms
            && objects[stair_end]
                .column
                .abs_diff(objects[stair_end - 1].column)
                > 0
            && objects[stair_end]
                .column
                .abs_diff(objects[stair_end - 1].column)
                <= config.staircase_max_lane_step
            && objects[stair_end].time.saturating_sub(objects[i].time) <= config.window_ms
        {
            stair_end += 1;
        }
        if stair_end - i >= 3 {
            let count = stair_end - i;
            let duration = objects[stair_end - 1].time.saturating_sub(objects[i].time);
            let spacing = duration as f64 / (count - 1) as f64;
            let density = if duration > 0 {
                count as f64 * 1000.0 / duration as f64
            } else {
                0.0
            };
            patterns.push(Pattern {
                kind: PatternKind::Staircase,
                event_range: [i, stair_end],
                start_time: objects[i].time,
                end_time: objects[stair_end - 1].time,
                confidence: 1.0,
                confidence_explanation:
                    "every adjacent lane step is nonzero and within the configured maximum".into(),
                features: PatternFeatures {
                    density_notes_per_second: density,
                    mean_spacing_ms: spacing,
                    lane_transitions: count - 1,
                    duration_ms: duration,
                },
            });
        }
        while j < objects.len()
            && objects[j].time.saturating_sub(objects[i].time) <= config.window_ms
        {
            let gap = objects[j].time.saturating_sub(objects[j - 1].time);
            let delta = objects[j].column.abs_diff(objects[j - 1].column);
            contains_chord |= objects[j].time == objects[j - 1].time
                && objects[j].column != objects[j - 1].column;
            if delta > config.staircase_max_lane_step || delta == 0 {
                staircase = false;
            }
            all_gaps_short &= gap <= config.chord_transition_max_spacing_ms;
            if delta > 0 {
                transitions += 1;
            } else {
                repeated_lane = true;
            }
            let keys = usize::from(chart.keys.max(1));
            if lane_hand(
                usize::from(objects[j - 1].column).min(keys - 1),
                keys,
                &config.lane_hands,
            ) != lane_hand(
                usize::from(objects[j].column).min(keys - 1),
                keys,
                &config.lane_hands,
            ) {
                hand_transitions += 1;
            }
            if delta != 0 {
                same_lane = false;
            }
            if gap > config.chord_transition_max_spacing_ms {
                chord_transition = false;
            } else if objects[j].time != objects[j - 1].time {
                chord_transition = true;
            }
            j += 1;
        }
        let count = j - i;
        if count >= 2 {
            let duration = objects[j - 1].time.saturating_sub(objects[i].time);
            let spacing = if count > 1 {
                duration as f64 / (count - 1) as f64
            } else {
                0.0
            };
            let density = if duration > 0 {
                count as f64 * 1000.0 / duration as f64
            } else {
                0.0
            };
            let push = |kind: PatternKind, confidence: f64, out: &mut Vec<Pattern>| {
                let confidence_explanation = match kind {
                    PatternKind::Stream | PatternKind::Handstream | PatternKind::Roll => format!(
                        "event density divided by the configured {:.1} notes/second threshold, capped at 1",
                        config.jumpstream_notes_per_second
                    ),
                    PatternKind::Jack => "consecutive repeated-lane notes; confidence is n/(n+1)".into(),
                    PatternKind::Staircase => "all lane steps meet the configured staircase bound".into(),
                    PatternKind::ChordTransition => "adjacent events are within the configured transition spacing".into(),
                    PatternKind::Chord => "simultaneous events occupy distinct lanes".into(),
                    PatternKind::HandTransition => "confidence is the fraction of adjacent events crossing hands".into(),
                    PatternKind::Mixed => "repeated-lane and changing-lane transitions coexist".into(),
                    PatternKind::Tap => "single source event".into(),
                    PatternKind::TechnicalTransition => "mixed lane repetition and hand movement".into(),
                };
                out.push(Pattern {
                    kind,
                    event_range: [i, j],
                    start_time: objects[i].time,
                    end_time: objects[j - 1].time,
                    confidence: confidence.clamp(0.0, 1.0),
                    confidence_explanation,
                    features: PatternFeatures {
                        density_notes_per_second: density,
                        mean_spacing_ms: spacing,
                        lane_transitions: transitions,
                        duration_ms: duration,
                    },
                });
            };
            if same_lane && count >= config.minimum_jack_notes {
                push(
                    PatternKind::Jack,
                    count as f64 / (count as f64 + 1.0),
                    &mut patterns,
                );
            }
            if staircase && transitions >= 2 {
                push(
                    PatternKind::Staircase,
                    transitions as f64 / (count - 1) as f64,
                    &mut patterns,
                );
            }
            if transitions >= config.roll_min_lane_transitions
                && density >= config.jumpstream_notes_per_second
            {
                push(
                    PatternKind::Roll,
                    (density / config.jumpstream_notes_per_second).min(1.0),
                    &mut patterns,
                );
            }
            if count >= 4 && density >= config.jumpstream_notes_per_second && !same_lane {
                push(
                    PatternKind::Stream,
                    (density / config.jumpstream_notes_per_second).min(1.0),
                    &mut patterns,
                );
            }
            if count >= 4 && density >= config.handstream_notes_per_second && hand_transitions >= 2
            {
                push(
                    PatternKind::Handstream,
                    (density / config.handstream_notes_per_second).min(1.0),
                    &mut patterns,
                );
            }
            if chord_transition && all_gaps_short {
                push(PatternKind::ChordTransition, 0.75, &mut patterns);
            }
            if contains_chord {
                push(PatternKind::Chord, 0.95, &mut patterns);
            }
            if hand_transitions >= 2 {
                push(
                    PatternKind::HandTransition,
                    hand_transitions as f64 / (count - 1) as f64,
                    &mut patterns,
                );
            }
            if count >= 4 && repeated_lane && transitions > 0 {
                push(PatternKind::Mixed, 0.65, &mut patterns);
                push(PatternKind::TechnicalTransition, 0.65, &mut patterns);
            }
        } else {
            let event = &objects[i];
            patterns.push(Pattern {
                kind: PatternKind::Tap,
                event_range: [i, i + 1],
                start_time: event.time,
                end_time: event.time,
                confidence: 1.0,
                confidence_explanation: "single source event".into(),
                features: PatternFeatures {
                    density_notes_per_second: 0.0,
                    mean_spacing_ms: 0.0,
                    lane_transitions: 0,
                    duration_ms: 0,
                },
            });
        }
        // Advance by one event for overlapping attribution; cap each candidate at window size.
        i += 1;
    }
    patterns.sort_by_key(|p| (p.event_range[0], p.event_range[1], pattern_order(p.kind)));
    patterns
}
fn pattern_order(kind: PatternKind) -> u8 {
    match kind {
        PatternKind::Tap => 0,
        PatternKind::Stream => 1,
        PatternKind::Handstream => 2,
        PatternKind::Jack => 3,
        PatternKind::Staircase => 4,
        PatternKind::Roll => 5,
        PatternKind::ChordTransition => 6,
        PatternKind::Chord => 7,
        PatternKind::HandTransition => 8,
        PatternKind::Mixed => 9,
        PatternKind::TechnicalTransition => 10,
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
        Skill::Trill => 9,
        Skill::HandAlternation => 10,
        Skill::DensityIncrease => 11,
        Skill::DensityDecrease => 12,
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
        assert!(classify_with_config_checked(&empty, &c).is_err());
    }

    #[test]
    fn explicit_hands_are_reflected_in_event_features_and_transitions() {
        let chart = mania_parser::parse(
            "osu file format v14\n[General]\nMode:3\n[Difficulty]\nCircleSize:4\n[HitObjects]\n64,192,0,1,0\n192,192,100,1,0\n64,192,200,1,0\n192,192,300,1,0\n64,192,400,1,0\n",
        )
        .unwrap();
        let config = ClassifierConfig {
            lane_hands: vec![Hand::Right, Hand::Left, Hand::Right, Hand::Right],
            ..ClassifierConfig::default()
        };
        let analysis = classify_with_config_checked(&chart, &config).unwrap();
        assert_eq!(analysis.features.events[2].hand, Hand::Right);
        assert_eq!(analysis.features.hand_assignments[2].hand, Hand::Right);
        assert!(analysis
            .patterns
            .iter()
            .any(|pattern| pattern.kind == PatternKind::HandTransition));
    }

    #[test]
    fn motif_ranges_are_valid_and_results_are_deterministic() {
        let chart = Chart {
            keys: 4,
            hit_objects: vec![
                HitObject {
                    time: 0,
                    end_time: 0,
                    column: 0,
                    is_hold: false,
                },
                HitObject {
                    time: 100,
                    end_time: 0,
                    column: 0,
                    is_hold: false,
                },
                HitObject {
                    time: 200,
                    end_time: 0,
                    column: 0,
                    is_hold: false,
                },
                HitObject {
                    time: 300,
                    end_time: 0,
                    column: 0,
                    is_hold: false,
                },
                HitObject {
                    time: 400,
                    end_time: 0,
                    column: 1,
                    is_hold: false,
                },
                HitObject {
                    time: 500,
                    end_time: 0,
                    column: 2,
                    is_hold: false,
                },
                HitObject {
                    time: 600,
                    end_time: 0,
                    column: 3,
                    is_hold: false,
                },
                HitObject {
                    time: 650,
                    end_time: 0,
                    column: 0,
                    is_hold: false,
                },
                HitObject {
                    time: 700,
                    end_time: 0,
                    column: 1,
                    is_hold: false,
                },
                HitObject {
                    time: 700,
                    end_time: 0,
                    column: 3,
                    is_hold: false,
                },
                HitObject {
                    time: 750,
                    end_time: 0,
                    column: 2,
                    is_hold: false,
                },
            ],
            ..Chart::default()
        };
        let config = ClassifierConfig {
            window_ms: 500,
            ..ClassifierConfig::default()
        };
        let first = classify_with_config(&chart, &config);
        let second = classify_with_config(&chart, &config);
        assert_eq!(first.patterns, second.patterns);
        assert!(first
            .patterns
            .iter()
            .all(|p| p.event_range[0] < p.event_range[1]
                && p.event_range[1] <= chart.hit_objects.len()
                && (0.0..=1.0).contains(&p.confidence)));
        for kind in [
            PatternKind::Jack,
            PatternKind::Staircase,
            PatternKind::Roll,
            PatternKind::Stream,
            PatternKind::ChordTransition,
            PatternKind::Chord,
        ] {
            assert!(
                first.patterns.iter().any(|p| p.kind == kind),
                "missing {kind:?}"
            );
        }
    }

    #[test]
    fn fixture_classifies_jacks_and_trills_with_feature_evidence() {
        let jack = mania_parser::parse(include_str!("../fixtures/jacks.osu")).unwrap();
        let jack_analysis = classify(&jack, 500);
        assert_eq!(jack_analysis.segments[0].skill, Skill::Jack);
        assert!(jack_analysis
            .features
            .jack_runs
            .iter()
            .any(|run| run.note_count >= 4));

        let trill = mania_parser::parse("osu file format v14\n[General]\nMode:3\n[Difficulty]\nCircleSize:4\n[HitObjects]\n64,192,0,1,0\n192,192,100,1,0\n64,192,200,1,0\n192,192,300,1,0\n64,192,400,1,0\n192,192,500,1,0\n").unwrap();
        let trill_analysis = classify(&trill, 600);
        assert_eq!(trill_analysis.segments[0].skill, Skill::Trill);
        assert_eq!(trill_analysis.segments[0].evidence.distinct_lanes, 2);
        assert_eq!(trill_analysis.segments[0].evidence.alternation_ratio, 1.0);
    }
}
