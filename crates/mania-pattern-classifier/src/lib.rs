use mania_parser::{Chart, HitObject};
use serde::{Deserialize, Serialize};
use std::cmp::Reverse;
use std::collections::{BTreeMap, BinaryHeap};

pub mod fixtures;
/// Bounded temporal feature extraction and rule-based pattern classification.
pub mod temporal;
pub mod windowed;

pub const SCHEMA_VERSION: u8 = 1;
pub const MAX_CHART_EVENTS: usize = 1_000_000;
pub const MAX_CHART_LANES: u8 = 32;
pub const MAX_CHART_DURATION_MS: i64 = 86_400_000;
const HASH_VERSION: &str = "mania-section-v1";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum PatternKind {
    Tap,
    Roll,
    Jack,
    ChordStream,
    HandTransition,
    HoldTransition,
    Bracket,
    Stair,
    Mixed,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Config {
    pub max_region_ms: i64,
    pub max_region_events: usize,
    pub max_transition_ms: i64,
    pub max_lane_step: u8,
    pub jack_min_notes: usize,
    pub roll_min_transitions: usize,
    /// Optional source-lane to analysis-lane mapping. Empty preserves source lanes.
    #[serde(default)]
    pub lane_mapping: Vec<u8>,
    /// Extra timing slack applied to the maximum transition gap when joining regions.
    #[serde(default)]
    pub timing_tolerance_ms: i64,
}
impl Default for Config {
    fn default() -> Self {
        Self {
            max_region_ms: 1_000,
            max_region_events: 64,
            max_transition_ms: 250,
            max_lane_step: 2,
            jack_min_notes: 3,
            roll_min_transitions: 3,
            lane_mapping: Vec::new(),
            timing_tolerance_ms: 0,
        }
    }
}
impl Config {
    pub fn validate(&self) -> Result<(), &'static str> {
        if self.max_region_ms <= 0
            || self.max_transition_ms <= 0
            || self.max_region_events == 0
            || self.jack_min_notes < 2
            || self.roll_min_transitions == 0
            || self.max_lane_step == 0
            || self.timing_tolerance_ms < 0
        {
            return Err("region, transition, lane-step, and pattern thresholds must be positive, and timing tolerance must be nonnegative (jack_min_notes >= 2)");
        }
        Ok(())
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Evidence {
    pub event_count: usize,
    pub distinct_lanes: usize,
    pub repeated_lane_ratio: f64,
    pub lane_transitions: usize,
    pub hand_transitions: usize,
    pub mean_spacing_ms: f64,
    pub chord_events: usize,
    pub hold_transitions: usize,
    pub rule: String,
    pub confidence: f64,
    pub feature_evidence: Vec<FeatureEvidence>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct FeatureEvidence {
    pub feature: String,
    pub value: f64,
    pub threshold: f64,
    pub supports_classification: bool,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Section {
    pub event_range: [usize; 2],
    pub source_events: Vec<HitObject>,
    pub start_time: i64,
    pub end_time: i64,
    pub kind: PatternKind,
    pub features: Evidence,
    pub fingerprint: String,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Classification {
    pub schema_version: u8,
    pub fingerprint_semantics: String,
    pub sections: Vec<Section>,
    pub summary: BTreeMap<String, usize>,
}

/// Segments sorted chart events into bounded regions. Simultaneous notes stay in one region.
pub fn classify(chart: &Chart, config: &Config) -> Result<Classification, &'static str> {
    config.validate()?;
    let events = &chart.hit_objects;
    if chart.keys == 0 || chart.keys > MAX_CHART_LANES {
        return Err("chart lane count must be in 1..=32");
    }
    if !config.lane_mapping.is_empty()
        && (config.lane_mapping.len() != usize::from(chart.keys)
            || config
                .lane_mapping
                .iter()
                .any(|lane| *lane >= MAX_CHART_LANES))
    {
        return Err("lane_mapping must provide one valid analysis lane per chart lane");
    }
    if events.len() > MAX_CHART_EVENTS {
        return Err("chart event count exceeds 1,000,000");
    }
    if events.iter().any(|event| {
        event.column >= chart.keys
            || event.time < 0
            || event.end_time < event.time
            || event.end_time > MAX_CHART_DURATION_MS
            || (!event.is_hold && event.end_time != event.time)
    }) {
        return Err("chart contains malformed hit objects");
    }
    if events.windows(2).any(|pair| pair[0].time > pair[1].time) {
        return Err("hit objects must be sorted by time");
    }
    let mapped_events: Vec<HitObject> = events
        .iter()
        .map(|event| {
            let mut mapped = event.clone();
            if !config.lane_mapping.is_empty() {
                mapped.column = config.lane_mapping[usize::from(event.column)];
            }
            mapped
        })
        .collect();
    let events = &mapped_events;
    let mut sections = Vec::new();
    let mut start = 0;
    while start < events.len() {
        let mut end = start + 1;
        while end < events.len() {
            let elapsed = events[end].time.saturating_sub(events[start].time);
            if events[end].time != events[end - 1].time
                && (elapsed > config.max_region_ms
                    || end - start >= config.max_region_events
                    || events[end].time.saturating_sub(events[end - 1].time)
                        > config
                            .max_transition_ms
                            .saturating_add(config.timing_tolerance_ms))
            {
                break;
            }
            end += 1;
        }
        if end - start > config.max_region_events {
            return Err("simultaneous event group exceeds max_region_events");
        }
        let slice = &events[start..end];
        let mut features = features(slice);
        let kind = label(slice, &features, config);
        let support = features
            .feature_evidence
            .iter()
            .filter(|item| item.supports_classification)
            .count();
        features.confidence = if support == 0 {
            0.0
        } else {
            (support as f64 / features.feature_evidence.len() as f64).clamp(0.0, 1.0)
        };
        features.feature_evidence.push(FeatureEvidence {
            feature: "selected_motif".into(),
            value: match kind {
                PatternKind::Tap => 0.0,
                _ => 1.0,
            },
            threshold: 1.0,
            supports_classification: kind != PatternKind::Tap && kind != PatternKind::Mixed,
        });
        sections.push(Section {
            event_range: [start, end],
            source_events: chart.hit_objects[start..end].to_vec(),
            start_time: slice[0].time,
            end_time: slice[slice.len() - 1].time,
            kind,
            features,
            fingerprint: fingerprint(slice),
        });
        start = end;
    }
    let mut summary = BTreeMap::new();
    for section in &sections {
        let name = match section.kind {
            PatternKind::Tap => "tap",
            PatternKind::Roll => "roll",
            PatternKind::Jack => "jack",
            PatternKind::ChordStream => "chord-stream",
            PatternKind::HandTransition => "hand-transition",
            PatternKind::HoldTransition => "hold-transition",
            PatternKind::Bracket => "bracket",
            PatternKind::Stair => "stair",
            PatternKind::Mixed => "mixed",
        };
        *summary.entry(name.to_owned()).or_insert(0) += 1;
    }
    Ok(Classification { schema_version: SCHEMA_VERSION, fingerprint_semantics: "v1: absolute offset removed; lanes ranked by first occurrence; relative millisecond gaps and hold durations retained; event ordering canonicalized by (time, normalized lane, hold)".into(), sections, summary })
}

fn features(events: &[HitObject]) -> Evidence {
    let lanes = canonical_lanes(events);
    let mut lane_counts = [0usize; MAX_CHART_LANES as usize];
    for event in events {
        lane_counts[usize::from(event.column)] += 1;
    }
    let max_lane = lane_counts.iter().copied().max().unwrap_or(0);
    let midpoint = lanes.len().div_ceil(2);
    let hand = |lane: u8| lanes.iter().position(|x| *x == lane).unwrap_or(0) < midpoint;
    let mut lane_transitions = 0;
    let mut hand_transitions = 0;
    let mut chord_events = 0;
    let mut hold_transitions = 0;
    let mut onset_count = 0;
    let mut previous_single_lane = None;
    let mut active_holds = BinaryHeap::<Reverse<(i64, u8)>>::new();
    let mut active_hold_lanes = [0usize; MAX_CHART_LANES as usize];
    let mut active_hold_count = 0usize;
    let mut cursor = 0;
    while cursor < events.len() {
        let time = events[cursor].time;
        while active_holds
            .peek()
            .is_some_and(|Reverse((end_time, _))| *end_time <= time)
        {
            if let Some(Reverse((_, lane))) = active_holds.pop() {
                active_hold_lanes[usize::from(lane)] -= 1;
                active_hold_count -= 1;
            }
        }
        let mut end = cursor + 1;
        while end < events.len() && events[end].time == time {
            end += 1;
        }
        let group = &events[cursor..end];
        onset_count += 1;
        if group.len() > 1 {
            chord_events += group.len() - 1;
            previous_single_lane = None;
        } else {
            let lane = group[0].column;
            if let Some(previous_lane) = previous_single_lane {
                lane_transitions += usize::from(previous_lane != lane);
                hand_transitions += usize::from(hand(previous_lane) != hand(lane));
            }
            previous_single_lane = Some(lane);
        }
        for event in group {
            hold_transitions += active_hold_count - active_hold_lanes[usize::from(event.column)];
        }
        for event in group {
            if event.is_hold && event.end_time > event.time {
                active_holds.push(Reverse((event.end_time, event.column)));
                active_hold_lanes[usize::from(event.column)] += 1;
                active_hold_count += 1;
            }
        }
        cursor = end;
    }
    let duration = events.last().unwrap().time.saturating_sub(events[0].time);
    let rule = format!("{} events; {} distinct lanes; repeated-lane ratio {:.3}; {} lane transitions; {} hand transitions; {} chord continuations; {} hold transitions", events.len(), lanes.len(), max_lane as f64 / events.len() as f64, lane_transitions, hand_transitions, chord_events, hold_transitions);
    Evidence {
        event_count: events.len(),
        distinct_lanes: lanes.len(),
        repeated_lane_ratio: max_lane as f64 / events.len() as f64,
        lane_transitions,
        hand_transitions,
        mean_spacing_ms: if onset_count > 1 {
            duration as f64 / (onset_count - 1) as f64
        } else {
            0.0
        },
        chord_events,
        hold_transitions,
        rule,
        confidence: 0.0,
        feature_evidence: vec![
            FeatureEvidence {
                feature: "repeated_lane_ratio".into(),
                value: max_lane as f64 / events.len() as f64,
                threshold: 0.6,
                supports_classification: max_lane as f64 / events.len() as f64 >= 0.6,
            },
            FeatureEvidence {
                feature: "lane_transitions".into(),
                value: lane_transitions as f64,
                threshold: 2.0,
                supports_classification: lane_transitions >= 2,
            },
            FeatureEvidence {
                feature: "hand_transitions".into(),
                value: hand_transitions as f64,
                threshold: 1.0,
                supports_classification: hand_transitions > 0,
            },
            FeatureEvidence {
                feature: "chord_events".into(),
                value: chord_events as f64,
                threshold: 1.0,
                supports_classification: chord_events > 0,
            },
            FeatureEvidence {
                feature: "hold_transitions".into(),
                value: hold_transitions as f64,
                threshold: 1.0,
                supports_classification: hold_transitions > 0,
            },
        ],
    }
}
fn label(events: &[HitObject], f: &Evidence, c: &Config) -> PatternKind {
    if events.len() == 1 {
        PatternKind::Tap
    } else if f.distinct_lanes == 1 && events.len() >= c.jack_min_notes {
        PatternKind::Jack
    } else if f.chord_events > 0 {
        if has_bracket(events) {
            PatternKind::Bracket
        } else {
            PatternKind::ChordStream
        }
    } else if f.hold_transitions > 0 {
        PatternKind::HoldTransition
    } else if events.len() >= 4 && is_stair(events, c.max_lane_step) {
        PatternKind::Stair
    } else if f.lane_transitions >= c.roll_min_transitions && f.repeated_lane_ratio < 0.6 {
        PatternKind::Roll
    } else if f.hand_transitions > 0 {
        PatternKind::HandTransition
    } else if events.len() >= 2 && events.iter().any(|event| event.is_hold) {
        PatternKind::Bracket
    } else {
        PatternKind::Mixed
    }
}

fn is_stair(events: &[HitObject], max_lane_step: u8) -> bool {
    let direction = events[1].column as i16 - events[0].column as i16;
    direction.abs() <= i16::from(max_lane_step)
        && direction != 0
        && events.windows(2).all(|pair| {
            pair[1].time > pair[0].time
                && pair[1].column as i16 - pair[0].column as i16 == direction
        })
}

fn has_bracket(events: &[HitObject]) -> bool {
    events
        .windows(2)
        .any(|pair| pair[0].time == pair[1].time && pair[0].column != pair[1].column)
        && events.len() > 2
}

/// FNV-1a 64-bit digest over canonical events. No randomized hasher or platform-endian bytes.
pub fn fingerprint(events: &[HitObject]) -> String {
    let lanes = canonical_lanes(events);
    let normalized: Vec<_> = events
        .iter()
        .map(|e| {
            (
                e.time.saturating_sub(events.first().map_or(0, |x| x.time)),
                lanes.iter().position(|x| *x == e.column).unwrap_or(0) as u8,
                e.end_time.saturating_sub(e.time).max(0),
                e.is_hold,
            )
        })
        .collect();
    let mut canonical = normalized;
    canonical.sort_unstable();
    let mut hash = 0xcbf29ce484222325u64;
    for byte in HASH_VERSION
        .bytes()
        .chain(canonical.iter().flat_map(|(t, l, d, h)| {
            t.to_le_bytes()
                .into_iter()
                .chain([*l])
                .chain(d.to_le_bytes())
                .chain([u8::from(*h)])
        }))
    {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(0x100000001b3);
    }
    format!("{HASH_VERSION}:{hash:016x}")
}

fn canonical_lanes(events: &[HitObject]) -> Vec<u8> {
    let mut lanes = Vec::new();
    let mut seen = [false; 256];
    for event in events {
        let lane = usize::from(event.column);
        if !seen[lane] {
            seen[lane] = true;
            lanes.push(event.column);
        }
    }
    lanes
}

pub fn compare_fingerprints(a: &str, b: &str) -> bool {
    a == b
}

#[cfg(test)]
mod tests {
    use super::*;
    fn chart(events: Vec<HitObject>) -> Chart {
        Chart {
            keys: 4,
            hit_objects: events,
            ..Chart::default()
        }
    }
    fn note(t: i64, l: u8) -> HitObject {
        HitObject {
            time: t,
            end_time: t,
            column: l,
            is_hold: false,
        }
    }
    #[test]
    fn segmentation_is_bounded_explainable_and_deterministic() {
        let c = chart(vec![
            note(0, 0),
            note(100, 0),
            note(200, 1),
            note(300, 2),
            note(1_000, 3),
        ]);
        let result = classify(&c, &Config::default()).unwrap();
        assert!(result
            .sections
            .iter()
            .all(|s| s.event_range[1] - s.event_range[0] <= 64));
        assert!(result
            .sections
            .iter()
            .any(|s| s.kind == PatternKind::HandTransition));
        assert_eq!(
            serde_json::to_vec(&result).unwrap(),
            serde_json::to_vec(&classify(&c, &Config::default()).unwrap()).unwrap()
        );
        assert!(!result.sections[0].features.rule.is_empty());
        assert!((0.0..=1.0).contains(&result.sections[0].features.confidence));
    }
    #[test]
    fn fingerprint_ignores_offset_and_lane_names_but_keeps_spacing() {
        let a = vec![note(0, 0), note(90, 1), note(210, 0)];
        let b = vec![note(900, 3), note(990, 2), note(1_110, 3)];
        let c = vec![note(900, 3), note(1_000, 2), note(1_110, 3)];
        assert_eq!(fingerprint(&a), fingerprint(&b));
        assert_ne!(fingerprint(&a), fingerprint(&c));
    }
    #[test]
    fn sparse_and_simultaneous_events_are_safe() {
        let c = chart(vec![note(5, 0), note(5, 1), note(9_000, 3)]);
        let out = classify(&c, &Config::default()).unwrap();
        assert_eq!(out.sections.len(), 2);
        assert_eq!(out.sections[0].kind, PatternKind::ChordStream);
        assert_eq!(out.sections[1].kind, PatternKind::Tap);
    }

    #[test]
    fn multi_event_chord_remains_a_bracket() {
        let c = chart(vec![note(0, 0), note(0, 2), note(100, 1)]);
        assert_eq!(
            classify(&c, &Config::default()).unwrap().sections[0].kind,
            PatternKind::Bracket
        );
    }

    #[test]
    fn features_treat_chords_as_one_onset_and_count_hold_interactions_once() {
        let mut hold = note(0, 0);
        hold.is_hold = true;
        hold.end_time = 200;
        let chord = vec![note(0, 0), note(0, 2), note(0, 1), note(0, 3), note(100, 0)];
        let chord_features = features(&chord);
        assert_eq!(chord_features.chord_events, 3);
        assert_eq!(chord_features.lane_transitions, 0);
        assert_eq!(chord_features.hand_transitions, 0);
        assert_eq!(chord_features.mean_spacing_ms, 100.0);

        let hold_features = features(&[hold, note(50, 1), note(75, 0), note(200, 1)]);
        assert_eq!(hold_features.hold_transitions, 1);
    }

    #[test]
    fn rejects_out_of_bounds_charts_and_classifies_lane_motifs() {
        let mut invalid = chart(vec![note(0, 0)]);
        invalid.keys = 0;
        assert!(classify(&invalid, &Config::default()).is_err());
        let stair = chart(vec![note(0, 0), note(100, 1), note(200, 2), note(300, 3)]);
        assert_eq!(
            classify(&stair, &Config::default()).unwrap().sections[0].kind,
            PatternKind::Stair
        );
        let bracket = chart(vec![note(0, 0), note(0, 2)]);
        assert_eq!(
            classify(&bracket, &Config::default()).unwrap().sections[0].kind,
            PatternKind::ChordStream
        );
    }

    #[test]
    fn mapping_tolerance_hold_transitions_and_counts_are_exposed() {
        let mut hold = note(0, 0);
        hold.is_hold = true;
        hold.end_time = 500;
        let c = chart(vec![hold, note(100, 1), note(300, 1)]);
        let config = Config {
            timing_tolerance_ms: 50,
            ..Config::default()
        };
        let report = classify(&c, &config).unwrap();
        assert_eq!(report.sections.len(), 1);
        assert_eq!(report.sections[0].kind, PatternKind::HoldTransition);
        assert_eq!(report.sections[0].features.hold_transitions, 2);
        assert_eq!(report.sections[0].source_events.len(), 3);
        assert_eq!(report.summary.get("hold-transition"), Some(&1));

        let mapped = Config {
            lane_mapping: vec![0, 0, 1, 1],
            ..Config::default()
        };
        let mapped_chart = chart(vec![note(0, 0), note(100, 1), note(200, 0)]);
        assert_eq!(
            classify(&mapped_chart, &mapped).unwrap().sections[0].kind,
            PatternKind::Jack
        );
    }

    #[test]
    fn simultaneous_chord_cannot_exceed_segment_event_bound() {
        let c = chart(vec![note(0, 0), note(0, 1), note(0, 2)]);
        let config = Config {
            max_region_events: 2,
            ..Config::default()
        };
        assert!(classify(&c, &config).is_err());
    }
}
