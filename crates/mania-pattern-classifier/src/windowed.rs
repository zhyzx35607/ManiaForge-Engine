use mania_parser::{Chart, HitObject};
use serde::{Deserialize, Serialize};
use std::cmp::Reverse;
use std::collections::btree_map::Entry;
use std::collections::{BTreeMap, BinaryHeap};

pub const SCHEMA_VERSION: u8 = 2;
pub const FEATURE_VERSION: u8 = 2;
const MAX_EVENTS: usize = 1_000_000;
const MAX_DURATION_MS: i64 = 86_400_000;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Config {
    pub window_ms: i64,
    /// Percentage overlap between adjacent windows; capped to keep each event in at most two windows.
    pub overlap_percent: u8,
    pub minimum_stream_nps: f64,
    pub minimum_jack_ratio: f64,
    pub minimum_chord_ratio: f64,
    pub minimum_confidence: f64,
    pub minimum_hold_interactions: usize,
    pub minimum_jump_size: usize,
    pub minimum_roll_transitions: usize,
    pub minimum_hand_lock_ratio: f64,
    pub minimum_lane_transitions: usize,
    pub minimum_handstream_alternation_ratio: f64,
    pub minimum_chordstream_ratio: f64,
    pub minimum_crossover_transitions: usize,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            window_ms: 500,
            overlap_percent: 50,
            minimum_stream_nps: 7.0,
            minimum_jack_ratio: 0.4,
            minimum_chord_ratio: 0.2,
            minimum_confidence: 0.35,
            minimum_hold_interactions: 1,
            minimum_jump_size: 2,
            minimum_roll_transitions: 3,
            minimum_hand_lock_ratio: 0.6,
            minimum_lane_transitions: 3,
            minimum_handstream_alternation_ratio: 0.75,
            minimum_chordstream_ratio: 0.6,
            minimum_crossover_transitions: 2,
        }
    }
}

impl Config {
    pub fn validate(&self, keys: u8) -> Result<(), String> {
        if keys == 0 || keys > 32 {
            return Err("chart lane count must be in 1..=32".into());
        }
        if self.window_ms <= 0 {
            return Err("window_ms must be positive".into());
        }
        if self.window_ms > MAX_DURATION_MS {
            return Err(format!("window_ms must not exceed {MAX_DURATION_MS}"));
        }
        if self.overlap_percent > 50 {
            return Err("overlap_percent must be in 0..=50".into());
        }
        for (name, value) in [
            ("minimum_stream_nps", self.minimum_stream_nps),
            ("minimum_jack_ratio", self.minimum_jack_ratio),
            ("minimum_chord_ratio", self.minimum_chord_ratio),
            ("minimum_confidence", self.minimum_confidence),
            ("minimum_hand_lock_ratio", self.minimum_hand_lock_ratio),
            (
                "minimum_handstream_alternation_ratio",
                self.minimum_handstream_alternation_ratio,
            ),
            ("minimum_chordstream_ratio", self.minimum_chordstream_ratio),
        ] {
            if !value.is_finite() || (name != "minimum_stream_nps" && !(0.0..=1.0).contains(&value))
            {
                return Err(format!("{name} must be finite and in [0, 1]"));
            }
            if name == "minimum_stream_nps" && value <= 0.0 {
                return Err("minimum_stream_nps must be positive".into());
            }
        }
        if self.minimum_crossover_transitions == 0 {
            return Err("minimum_crossover_transitions must be positive".into());
        }
        Ok(())
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct WindowFeatures {
    pub start_time: i64,
    pub end_time: i64,
    pub event_indices: Vec<usize>,
    pub onset_count: usize,
    pub lane_occupancy: Vec<usize>,
    pub intervals_ms: Vec<i64>,
    pub mean_inter_onset_ms: f64,
    pub chord_events: usize,
    pub chord_onsets: usize,
    pub mean_chord_size: f64,
    pub hold_events: usize,
    pub hold_interactions: usize,
    pub alternation_ratio: f64,
    pub hand_alternation_ratio: f64,
    pub repeated_lane_ratio: f64,
    pub notes_per_second: f64,
    pub onsets_per_second: f64,
    pub jump_events: usize,
    pub roll_transitions: usize,
    pub hand_lock_ratio: f64,
    pub lane_transitions: usize,
    pub crossover_transitions: usize,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Evidence {
    pub feature: String,
    pub value: f64,
    pub threshold: f64,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Label {
    pub name: String,
    pub confidence: f64,
    pub evidence: Vec<Evidence>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Segment {
    pub start_time: i64,
    pub end_time: i64,
    pub event_range: [usize; 2],
    pub labels: Vec<Label>,
    pub confidence: f64,
    pub ambiguous: bool,
    pub low_confidence: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Diagnostic {
    pub code: String,
    pub message: String,
    pub event_range: Option<[usize; 2]>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Classification {
    pub report_schema: String,
    pub schema_version: u8,
    pub feature_version: u8,
    pub windows: Vec<WindowFeatures>,
    pub segments: Vec<Segment>,
    pub summary: BTreeMap<String, usize>,
    pub diagnostics: Vec<Diagnostic>,
}

pub fn classify(chart: &Chart, config: &Config) -> Result<Classification, String> {
    config.validate(chart.keys)?;
    if chart.hit_objects.len() > MAX_EVENTS {
        return Err(format!("chart event count exceeds {MAX_EVENTS}"));
    }
    if chart.hit_objects.iter().any(|o| {
        o.column >= chart.keys
            || o.time < 0
            || o.time > MAX_DURATION_MS
            || o.end_time < o.time
            || o.end_time > MAX_DURATION_MS
            || (!o.is_hold && o.end_time != o.time)
    }) {
        return Err("chart contains malformed hit objects".into());
    }
    if chart
        .hit_objects
        .windows(2)
        .any(|pair| pair[0].time > pair[1].time)
    {
        return Err("hit objects must be sorted by time".into());
    }
    let windows = extract_windows(
        &chart.hit_objects,
        chart.keys,
        config.window_ms,
        config.overlap_percent,
    );
    let mut raw = Vec::new();
    for (i, feature) in windows.iter().enumerate() {
        let mut labels = Vec::new();
        let chord_ratio = feature.chord_events as f64 / feature.event_indices.len().max(1) as f64;
        let jack = feature.repeated_lane_ratio;
        if feature.onset_count >= 3
            && feature.chord_onsets == 0
            && jack >= config.minimum_jack_ratio
        {
            labels.push(label(
                "jack",
                jack,
                "repeated_lane_ratio",
                jack,
                config.minimum_jack_ratio,
            ));
        }
        if feature.onset_count >= 4
            && feature.onsets_per_second >= config.minimum_stream_nps
            && feature.alternation_ratio >= 0.5
            && chord_ratio < 0.5
        {
            labels.push(label_with_evidence(
                "stream",
                (feature.onsets_per_second / (config.minimum_stream_nps * 1.5)).min(1.0)
                    * feature.alternation_ratio,
                vec![
                    Evidence {
                        feature: "onset_count".into(),
                        value: feature.onset_count as f64,
                        threshold: 4.0,
                    },
                    Evidence {
                        feature: "onsets_per_second".into(),
                        value: feature.onsets_per_second,
                        threshold: config.minimum_stream_nps,
                    },
                    Evidence {
                        feature: "lane_alternation_ratio".into(),
                        value: feature.alternation_ratio,
                        threshold: 0.5,
                    },
                    Evidence {
                        feature: "non_chord_event_ratio".into(),
                        value: 1.0 - chord_ratio,
                        threshold: 0.5,
                    },
                ],
            ));
        }
        let occupied_lanes = feature
            .lane_occupancy
            .iter()
            .filter(|&&count| count > 0)
            .count();
        if feature.event_indices.len() >= 4
            && occupied_lanes == 2
            && feature.chord_events == 0
            && feature.alternation_ratio >= 0.8
        {
            labels.push(label(
                "trill",
                feature.alternation_ratio,
                "alternation_ratio",
                feature.alternation_ratio,
                0.8,
            ));
        }
        if feature.onset_count >= 4
            && feature.hand_alternation_ratio >= config.minimum_handstream_alternation_ratio
            && feature.onsets_per_second >= config.minimum_stream_nps
            && chord_ratio < 0.5
        {
            labels.push(label_with_evidence(
                "handstream",
                feature
                    .hand_alternation_ratio
                    .min((feature.onsets_per_second / (config.minimum_stream_nps * 1.5)).min(1.0)),
                vec![
                    Evidence {
                        feature: "onset_count".into(),
                        value: feature.onset_count as f64,
                        threshold: 4.0,
                    },
                    Evidence {
                        feature: "onsets_per_second".into(),
                        value: feature.onsets_per_second,
                        threshold: config.minimum_stream_nps,
                    },
                    Evidence {
                        feature: "hand_alternation_ratio".into(),
                        value: feature.hand_alternation_ratio,
                        threshold: config.minimum_handstream_alternation_ratio,
                    },
                    Evidence {
                        feature: "non_chord_event_ratio".into(),
                        value: 1.0 - chord_ratio,
                        threshold: 0.5,
                    },
                ],
            ));
        }
        if feature.chord_onsets >= 2 && chord_ratio >= config.minimum_chordstream_ratio {
            labels.push(label_with_evidence(
                "chordstream",
                chord_ratio,
                vec![
                    Evidence {
                        feature: "chord_event_ratio".into(),
                        value: chord_ratio,
                        threshold: config.minimum_chordstream_ratio,
                    },
                    Evidence {
                        feature: "chord_onset_count".into(),
                        value: feature.chord_onsets as f64,
                        threshold: 2.0,
                    },
                ],
            ));
        }
        if chord_ratio >= config.minimum_chord_ratio
            && feature.repeated_lane_ratio >= config.minimum_jack_ratio
        {
            labels.push(label(
                "chordjack",
                chord_ratio.min(feature.repeated_lane_ratio),
                "chord_event_and_repetition_ratio",
                chord_ratio.min(feature.repeated_lane_ratio),
                config.minimum_chord_ratio.max(config.minimum_jack_ratio),
            ));
        }
        if feature.onset_count >= 4
            && feature.onsets_per_second >= config.minimum_stream_nps * 1.5
            && feature.lane_transitions >= config.minimum_lane_transitions
        {
            labels.push(label_with_evidence(
                "dense-transition",
                (feature.onsets_per_second / (config.minimum_stream_nps * 2.0)).min(1.0),
                vec![
                    Evidence {
                        feature: "onset_count".into(),
                        value: feature.onset_count as f64,
                        threshold: 4.0,
                    },
                    Evidence {
                        feature: "onsets_per_second".into(),
                        value: feature.onsets_per_second,
                        threshold: config.minimum_stream_nps * 1.5,
                    },
                    Evidence {
                        feature: "lane_transition_count".into(),
                        value: feature.lane_transitions as f64,
                        threshold: config.minimum_lane_transitions as f64,
                    },
                ],
            ));
        }
        if chord_ratio >= config.minimum_chord_ratio {
            labels.push(label(
                "chord-burst",
                chord_ratio,
                "chord_event_ratio",
                chord_ratio,
                config.minimum_chord_ratio,
            ));
        }
        if feature.hand_alternation_ratio >= 0.75
            && feature.repeated_lane_ratio < 0.5
            && feature.event_indices.len() >= 4
        {
            labels.push(label(
                "hand-alternation",
                feature.hand_alternation_ratio,
                "hand_alternation_ratio",
                feature.hand_alternation_ratio,
                0.75,
            ));
        }
        if feature.hold_interactions >= config.minimum_hold_interactions
            && feature.hold_interactions > 0
        {
            labels.push(label(
                "hold-interaction",
                (feature.hold_interactions as f64 / feature.hold_events.max(1) as f64).min(1.0),
                "hold_interaction_count",
                feature.hold_interactions as f64,
                config.minimum_hold_interactions as f64,
            ));
        }
        if feature.jump_events >= config.minimum_jump_size {
            labels.push(label(
                "jump",
                feature.jump_events as f64,
                "simultaneous_jump_notes",
                config.minimum_jump_size as f64,
                config.minimum_jump_size as f64,
            ));
        }
        if feature.roll_transitions >= config.minimum_roll_transitions {
            labels.push(label(
                "roll",
                feature.roll_transitions as f64,
                "rapid_lane_transitions",
                feature.roll_transitions as f64,
                config.minimum_roll_transitions as f64,
            ));
        }
        if feature.hand_lock_ratio >= config.minimum_hand_lock_ratio {
            labels.push(label(
                "hand-lock",
                feature.hand_lock_ratio,
                "same_hand_transition_ratio",
                feature.hand_lock_ratio,
                config.minimum_hand_lock_ratio,
            ));
        }
        if feature.lane_transitions >= config.minimum_lane_transitions {
            labels.push(label(
                "lane-transition",
                feature.lane_transitions as f64,
                "lane_transition_count",
                feature.lane_transitions as f64,
                config.minimum_lane_transitions as f64,
            ));
        }
        if feature.crossover_transitions >= config.minimum_crossover_transitions {
            labels.push(label(
                "crossover-like",
                feature.crossover_transitions as f64
                    / (config.minimum_crossover_transitions as f64 * 2.0),
                "crossover_direction_reversals",
                feature.crossover_transitions as f64,
                config.minimum_crossover_transitions as f64,
            ));
        }
        if labels.is_empty() {
            labels.push(label(
                "mixed",
                0.25,
                "notes_per_second",
                feature.notes_per_second,
                config.minimum_stream_nps,
            ));
        }
        labels.sort_by(|a, b| a.name.cmp(&b.name));
        raw.push((i, labels));
    }
    let segments = merge_segments(&windows, &raw, config.minimum_confidence);
    let mut diagnostics: Vec<Diagnostic> = chart
        .warnings
        .iter()
        .map(|warning| Diagnostic {
            code: "chart_warning".into(),
            message: warning.clone(),
            event_range: None,
        })
        .collect();
    for segment in &segments {
        if segment.ambiguous {
            diagnostics.push(Diagnostic {
                code: "ambiguous_segment".into(),
                message: "multiple pattern labels apply to this segment".into(),
                event_range: Some(segment.event_range),
            });
        }
        if segment.low_confidence {
            diagnostics.push(Diagnostic {
                code: "low_confidence_segment".into(),
                message: "segment confidence is below the configured minimum".into(),
                event_range: Some(segment.event_range),
            });
        }
    }
    let mut summary = BTreeMap::new();
    for segment in &segments {
        for label in &segment.labels {
            *summary.entry(label.name.clone()).or_insert(0) += 1;
        }
    }
    Ok(Classification {
        report_schema: "mania-pattern-classification".into(),
        schema_version: SCHEMA_VERSION,
        feature_version: FEATURE_VERSION,
        windows,
        segments,
        summary,
        diagnostics,
    })
}

fn label(name: &str, confidence: f64, feature: &str, value: f64, threshold: f64) -> Label {
    Label {
        name: name.into(),
        confidence: confidence.clamp(0.0, 1.0),
        evidence: vec![Evidence {
            feature: feature.into(),
            value,
            threshold,
        }],
    }
}

fn label_with_evidence(name: &str, confidence: f64, evidence: Vec<Evidence>) -> Label {
    Label {
        name: name.into(),
        confidence: confidence.clamp(0.0, 1.0),
        evidence,
    }
}

fn extract_windows(
    events: &[HitObject],
    keys: u8,
    width: i64,
    overlap_percent: u8,
) -> Vec<WindowFeatures> {
    if events.is_empty() {
        return Vec::new();
    }
    let step = ((i128::from(width) * i128::from(100 - overlap_percent) + 99) / 100).max(1) as i64;
    let mut buckets = BTreeMap::<i64, (usize, usize)>::new();
    for (index, event) in events.iter().enumerate() {
        let mut start = event.time.div_euclid(step) * step;
        while event.time.saturating_sub(start) < width {
            match buckets.entry(start) {
                Entry::Vacant(entry) => {
                    entry.insert((index, index + 1));
                }
                Entry::Occupied(mut entry) => entry.get_mut().1 = index + 1,
            }
            if start < step {
                break;
            }
            start -= step;
        }
    }
    let mut result = Vec::with_capacity(buckets.len());
    let mut interaction_indices = vec![false; events.len()];
    let mut active_holds = BinaryHeap::<Reverse<(i64, u8)>>::new();
    let mut active_hold_lanes = vec![0usize; usize::from(keys)];
    let mut active_lane_count = 0usize;
    let mut cursor = 0usize;
    while cursor < events.len() {
        let time = events[cursor].time;
        while active_holds
            .peek()
            .is_some_and(|Reverse((end_time, _))| *end_time <= time)
        {
            if let Some(Reverse((_, lane))) = active_holds.pop() {
                let lane_count = &mut active_hold_lanes[usize::from(lane)];
                *lane_count -= 1;
                if *lane_count == 0 {
                    active_lane_count -= 1;
                }
            }
        }
        let mut end = cursor + 1;
        while end < events.len() && events[end].time == time {
            end += 1;
        }
        for (offset, event) in events[cursor..end].iter().enumerate() {
            let index = cursor + offset;
            let same_lane_active = active_hold_lanes[usize::from(event.column)] > 0;
            interaction_indices[index] = active_lane_count > usize::from(same_lane_active);
        }
        for event in &events[cursor..end] {
            if event.is_hold && event.end_time > event.time {
                active_holds.push(Reverse((event.end_time, event.column)));
                let lane_count = &mut active_hold_lanes[usize::from(event.column)];
                if *lane_count == 0 {
                    active_lane_count += 1;
                }
                *lane_count += 1;
            }
        }
        cursor = end;
    }
    for (start, (begin, cursor)) in buckets {
        let slice = &events[begin..cursor];
        let end = start.saturating_add(width);
        let mut occupancy = vec![0; usize::from(keys)];
        let mut chord_events = 0;
        let mut chord_onsets = 0;
        let mut chord_sum = 0usize;
        let mut chord_groups = 0usize;
        let mut groups = Vec::new();
        let mut p = 0;
        while p < slice.len() {
            let mut q = p + 1;
            while q < slice.len() && slice[q].time == slice[p].time {
                q += 1;
            }
            groups.push((p, q));
            if q - p > 1 {
                chord_events += q - p;
                chord_sum += q - p;
                chord_groups += 1;
                chord_onsets += 1;
            }
            p = q;
        }
        for event in slice {
            occupancy[usize::from(event.column)] += 1;
        }
        let hold_events = slice.iter().filter(|event| event.is_hold).count();
        let hold_interactions = interaction_indices[begin..cursor]
            .iter()
            .filter(|&&interacts| interacts)
            .count();
        let lane_groups: Vec<Vec<u8>> = groups
            .iter()
            .map(|&(group_start, group_end)| {
                let mut lanes: Vec<u8> = slice[group_start..group_end]
                    .iter()
                    .map(|event| event.column)
                    .collect();
                lanes.sort_unstable();
                lanes.dedup();
                lanes
            })
            .collect();
        let intervals: Vec<i64> = groups
            .windows(2)
            .map(|pair| slice[pair[1].0].time.saturating_sub(slice[pair[0].0].time))
            .collect();
        let alternations = lane_groups
            .windows(2)
            .filter(|pair| pair[0] != pair[1])
            .count();
        let repetitions = lane_groups
            .windows(2)
            .filter(|pair| pair[0] == pair[1])
            .count();
        let transition_count = groups.len().saturating_sub(1);
        let midpoint = keys / 2;
        let hand_sides: Vec<Option<bool>> = lane_groups
            .iter()
            .map(|lanes| {
                let first = lanes.first()? >= &midpoint;
                lanes
                    .iter()
                    .all(|lane| (*lane >= midpoint) == first)
                    .then_some(first)
            })
            .collect();
        let hand_transition_pairs: Vec<(bool, bool)> = hand_sides
            .windows(2)
            .filter_map(|pair| Some((pair[0]?, pair[1]?)))
            .collect();
        let hand_alternations = hand_transition_pairs
            .iter()
            .filter(|(from, to)| from != to)
            .count();
        let hand_lock_transitions = lane_groups
            .windows(2)
            .enumerate()
            .filter(|(index, pair)| {
                pair[0] != pair[1]
                    && hand_sides[*index].is_some()
                    && hand_sides[*index] == hand_sides[*index + 1]
            })
            .count();
        let crossing_directions: Vec<i8> = lane_groups
            .windows(2)
            .filter_map(|pair| {
                let from = *pair[0].first()?;
                let to = *pair[1].first()?;
                if pair[0].len() != 1 || pair[1].len() != 1 {
                    return None;
                }
                let from_hand = from >= midpoint;
                let to_hand = to >= midpoint;
                (from_hand != to_hand).then_some(if to > from { 1 } else { -1 })
            })
            .collect();
        let crossover_transitions = crossing_directions
            .windows(2)
            .filter(|pair| pair[0] != pair[1])
            .count();
        let elapsed = slice
            .last()
            .unwrap()
            .time
            .saturating_sub(slice[0].time)
            .max(1);
        let onset_count = groups.len();
        result.push(WindowFeatures {
            start_time: start,
            end_time: end,
            event_indices: (begin..cursor).collect(),
            onset_count,
            lane_occupancy: occupancy,
            intervals_ms: intervals.clone(),
            mean_inter_onset_ms: intervals.iter().sum::<i64>() as f64
                / intervals.len().max(1) as f64,
            chord_events,
            chord_onsets,
            mean_chord_size: if chord_events > 0 {
                chord_sum as f64 / chord_groups as f64
            } else {
                0.0
            },
            hold_events,
            hold_interactions,
            alternation_ratio: alternations as f64 / transition_count.max(1) as f64,
            hand_alternation_ratio: hand_alternations as f64
                / hand_transition_pairs.len().max(1) as f64,
            repeated_lane_ratio: repetitions as f64 / transition_count.max(1) as f64,
            notes_per_second: slice.len() as f64 * 1000.0 / elapsed as f64,
            onsets_per_second: if onset_count > 1 {
                onset_count as f64 * 1000.0 / elapsed as f64
            } else {
                0.0
            },
            jump_events: chord_events,
            roll_transitions: lane_groups
                .windows(2)
                .enumerate()
                .filter(|(index, pair)| {
                    pair[0] != pair[1]
                        && slice[groups[*index + 1].0].time - slice[groups[*index].0].time <= 180
                })
                .count(),
            hand_lock_ratio: hand_lock_transitions as f64 / transition_count.max(1) as f64,
            lane_transitions: alternations,
            crossover_transitions,
        });
    }
    result
}

fn merge_segments(
    windows: &[WindowFeatures],
    raw: &[(usize, Vec<Label>)],
    cutoff: f64,
) -> Vec<Segment> {
    let mut segments: Vec<Segment> = Vec::new();
    for (index, labels) in raw {
        let feature = &windows[*index];
        let names: Vec<&str> = labels.iter().map(|item| item.name.as_str()).collect();
        let compatible = segments.last().is_some_and(|segment| {
            segment.end_time >= feature.start_time
                && segment
                    .labels
                    .iter()
                    .map(|item| item.name.as_str())
                    .eq(names.iter().copied())
        });
        if compatible {
            let segment = segments.last_mut().unwrap();
            segment.end_time = segment.end_time.max(feature.end_time);
            segment.event_range[0] =
                segment.event_range[0].min(*feature.event_indices.first().unwrap());
            segment.event_range[1] =
                segment.event_range[1].max(feature.event_indices.last().unwrap() + 1);
            for (current, next) in segment.labels.iter_mut().zip(labels) {
                current.confidence = current.confidence.min(next.confidence);
                current.evidence.extend(next.evidence.clone());
            }
            segment.confidence = segment.confidence.min(
                segment
                    .labels
                    .iter()
                    .map(|item| item.confidence)
                    .fold(1.0, f64::min),
            );
            segment.low_confidence |= segment.labels.iter().any(|item| item.confidence < cutoff);
        } else {
            segments.push(Segment {
                start_time: feature.start_time,
                end_time: feature.end_time,
                event_range: [
                    *feature.event_indices.first().unwrap(),
                    feature.event_indices.last().unwrap() + 1,
                ],
                ambiguous: ambiguous_families(labels) > 1,
                low_confidence: labels.iter().any(|item| item.confidence < cutoff),
                labels: labels.clone(),
                confidence: labels
                    .iter()
                    .map(|item| item.confidence)
                    .fold(1.0, f64::min),
            });
        }
    }
    segments
}

fn ambiguous_families(labels: &[Label]) -> usize {
    labels
        .iter()
        .filter(|label| {
            matches!(
                label.name.as_str(),
                "jack"
                    | "stream"
                    | "trill"
                    | "handstream"
                    | "chordstream"
                    | "chordjack"
                    | "roll"
                    | "crossover-like"
            )
        })
        .count()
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
    fn tap(time: i64, column: u8) -> HitObject {
        HitObject {
            time,
            end_time: time,
            column,
            is_hold: false,
        }
    }
    #[test]
    fn extracts_and_classifies_overlapping_stream_and_jack_evidence_at_threshold() {
        let lanes = [0, 0, 1, 0, 1, 0, 1, 0];
        let input = chart(
            lanes
                .into_iter()
                .enumerate()
                .map(|(i, lane)| tap(i as i64 * 100, lane))
                .collect(),
        );
        let output = classify(
            &input,
            &Config {
                window_ms: 800,
                minimum_stream_nps: 7.0,
                minimum_jack_ratio: 1.0 / 7.0,
                ..Config::default()
            },
        )
        .unwrap();
        assert_eq!(output.windows[0].intervals_ms, vec![100; 7]);
        assert!(output.segments[0]
            .labels
            .iter()
            .any(|label| label.name == "stream"));
        let stream = output.segments[0]
            .labels
            .iter()
            .find(|label| label.name == "stream")
            .unwrap();
        for gate in [
            "onset_count",
            "onsets_per_second",
            "lane_alternation_ratio",
            "non_chord_event_ratio",
        ] {
            assert!(stream.evidence.iter().any(|item| item.feature == gate));
        }
        let handstream_input = chart(
            [0, 2, 0, 2, 0, 2, 0, 2]
                .into_iter()
                .enumerate()
                .map(|(index, lane)| tap(index as i64 * 100, lane))
                .collect(),
        );
        let handstream_report = classify(
            &handstream_input,
            &Config {
                window_ms: 800,
                ..Config::default()
            },
        )
        .unwrap();
        let handstream = handstream_report.segments[0]
            .labels
            .iter()
            .find(|label| label.name == "handstream")
            .unwrap();
        for gate in [
            "onset_count",
            "onsets_per_second",
            "hand_alternation_ratio",
            "non_chord_event_ratio",
        ] {
            assert!(handstream.evidence.iter().any(|item| item.feature == gate));
        }
        assert!(output.segments[0].ambiguous);
        assert_eq!(output.report_schema, "mania-pattern-classification");
        assert_eq!(
            output.segments[0].confidence,
            output.segments[0]
                .labels
                .iter()
                .map(|label| label.confidence)
                .fold(1.0, f64::min)
        );
        assert!(output
            .diagnostics
            .iter()
            .any(|item| item.code == "ambiguous_segment"));
    }

    #[test]
    fn carries_chart_warnings_into_versioned_report_diagnostics() {
        let mut input = chart(vec![tap(0, 0)]);
        input.warnings.push("recovered malformed source row".into());
        let output = classify(&input, &Config::default()).unwrap();
        assert_eq!(output.schema_version, SCHEMA_VERSION);
        assert_eq!(output.diagnostics[0].code, "chart_warning");
    }
    #[test]
    fn empty_and_malformed_charts_are_handled() {
        assert!(classify(&chart(Vec::new()), &Config::default())
            .unwrap()
            .segments
            .is_empty());
        assert!(classify(&chart(vec![tap(20, 0), tap(10, 1)]), &Config::default()).is_err());
        assert!(classify(&chart(vec![tap(0, 4)]), &Config::default()).is_err());
    }

    #[test]
    fn simultaneous_events_report_chord_burst_size_and_evidence() {
        let input = chart(vec![tap(0, 0), tap(0, 1), tap(100, 0), tap(100, 1)]);
        let output = classify(&input, &Config::default()).unwrap();
        assert_eq!(output.windows[0].chord_events, 4);
        assert_eq!(output.windows[0].mean_chord_size, 2.0);
        assert!(output.segments[0]
            .labels
            .iter()
            .any(|label| label.name == "chord-burst" && !label.evidence.is_empty()));
        assert!(!output.segments[0]
            .labels
            .iter()
            .any(|label| label.name == "stream" || label.name == "trill"));
        assert!(output.segments[0]
            .labels
            .iter()
            .any(|label| label.name == "jump"));

        let isolated_chord =
            classify(&chart(vec![tap(0, 0), tap(0, 1)]), &Config::default()).unwrap();
        assert!(!isolated_chord.segments[0].ambiguous);
        assert!(isolated_chord.segments[0]
            .labels
            .iter()
            .any(|label| label.name == "chord-burst"));
        assert!(isolated_chord.segments[0]
            .labels
            .iter()
            .any(|label| label.name == "jump"));
    }

    #[test]
    fn configurable_window_features_expose_roll_hand_lock_and_lane_changes() {
        let lanes = [0, 1, 0, 1, 2, 3, 2, 3];
        let input = chart(
            lanes
                .into_iter()
                .enumerate()
                .map(|(i, lane)| tap(i as i64 * 100, lane))
                .collect(),
        );
        let output = classify(
            &input,
            &Config {
                window_ms: 800,
                minimum_lane_transitions: 2,
                ..Config::default()
            },
        )
        .unwrap();
        assert_eq!(output.windows[0].roll_transitions, 7);
        assert_eq!(output.windows[0].lane_transitions, 7);
        assert!(output.windows[0].hand_lock_ratio > 0.0);
        let names: Vec<_> = output.segments[0]
            .labels
            .iter()
            .map(|item| item.name.as_str())
            .collect();
        assert!(names.contains(&"roll"));
        assert!(names.contains(&"hand-lock"));
        assert!(names.contains(&"lane-transition"));
    }

    #[test]
    fn hold_interactions_expire_at_the_release_time_and_ignore_the_held_lane() {
        let mut hold = tap(0, 0);
        hold.end_time = 300;
        hold.is_hold = true;
        let input = chart(vec![hold, tap(100, 0), tap(200, 1), tap(300, 1)]);
        let output = classify(&input, &Config::default()).unwrap();
        assert_eq!(output.windows[0].hold_interactions, 1);
    }

    #[test]
    fn rejects_lane_counts_outside_the_supported_chart_model() {
        let mut input = chart(vec![tap(0, 0)]);
        input.keys = 33;
        assert!(classify(&input, &Config::default()).is_err());
    }

    #[test]
    fn sparse_windows_scale_with_occupied_buckets() {
        let input = chart(vec![tap(0, 0), tap(86_000_000, 1)]);
        let output = classify(&input, &Config::default()).unwrap();
        assert_eq!(output.windows.len(), 3);
        assert_eq!(output.segments.len(), 2);
    }

    #[test]
    fn chordstream_and_crossover_have_source_ranged_feature_evidence() {
        let chord_chart = chart(
            (0..4)
                .flat_map(|beat| [0, 1].map(move |lane| tap(beat * 100, lane)))
                .collect(),
        );
        let chord_report = classify(&chord_chart, &Config::default()).unwrap();
        let chord_segment = &chord_report.segments[0];
        let chordstream = chord_segment
            .labels
            .iter()
            .find(|label| label.name == "chordstream")
            .unwrap();
        assert_eq!(chord_segment.event_range, [0, 8]);
        assert_eq!(chordstream.evidence.len(), 2);
        assert!(chordstream.evidence.iter().any(|item| {
            item.feature == "chord_event_ratio" && item.value == 1.0 && item.threshold == 0.6
        }));

        let crossover_chart = chart(
            [1, 2, 1, 2]
                .into_iter()
                .enumerate()
                .map(|(index, lane)| tap(index as i64 * 100, lane))
                .collect(),
        );
        let crossover_report = classify(
            &crossover_chart,
            &Config {
                minimum_crossover_transitions: 2,
                ..Config::default()
            },
        )
        .unwrap();
        assert_eq!(crossover_report.windows[0].crossover_transitions, 2);
        assert!(crossover_report.segments[0]
            .labels
            .iter()
            .any(|label| label.name == "crossover-like"));

        let odd_lane_chart = Chart {
            keys: 5,
            hit_objects: [1, 2, 1, 2]
                .into_iter()
                .enumerate()
                .map(|(index, lane)| tap(index as i64 * 100, lane))
                .collect(),
            ..Chart::default()
        };
        let odd_lane_report = classify(
            &odd_lane_chart,
            &Config {
                minimum_crossover_transitions: 2,
                ..Config::default()
            },
        )
        .unwrap();
        assert_eq!(odd_lane_report.windows[0].hand_alternation_ratio, 1.0);
        assert_eq!(odd_lane_report.windows[0].crossover_transitions, 2);
    }

    #[test]
    fn overlap_windows_are_bounded_and_share_original_event_ranges() {
        let input = chart(vec![tap(100, 0), tap(600, 1), tap(1_100, 0)]);
        let sliding = classify(
            &input,
            &Config {
                window_ms: 800,
                overlap_percent: 50,
                ..Config::default()
            },
        )
        .unwrap();
        assert_eq!(sliding.windows.len(), 3);
        assert_eq!(sliding.windows[0].event_indices, vec![0, 1]);
        assert_eq!(sliding.windows[1].event_indices, vec![1, 2]);
        assert_eq!(sliding.windows[2].event_indices, vec![2]);
        assert_eq!(sliding.windows[0].start_time, 0);
        assert_eq!(sliding.windows[1].start_time, 400);

        let disjoint = classify(
            &input,
            &Config {
                window_ms: 800,
                overlap_percent: 0,
                ..Config::default()
            },
        )
        .unwrap();
        assert_eq!(disjoint.windows.len(), 2);
    }

    #[test]
    fn a_chord_onset_cannot_fake_transition_families() {
        let input = chart(vec![tap(0, 0), tap(0, 1), tap(0, 2), tap(0, 3)]);
        let output = classify(&input, &Config::default()).unwrap();
        let feature = &output.windows[0];
        assert_eq!(feature.onset_count, 1);
        assert_eq!(feature.lane_transitions, 0);
        assert_eq!(feature.roll_transitions, 0);
        assert_eq!(feature.crossover_transitions, 0);
        let names: Vec<_> = output.segments[0]
            .labels
            .iter()
            .map(|label| label.name.as_str())
            .collect();
        for family in [
            "stream",
            "handstream",
            "dense-transition",
            "roll",
            "crossover-like",
        ] {
            assert!(!names.contains(&family));
        }
        assert!(!output.segments[0].ambiguous);
        assert!(names.contains(&"jump"));
        assert!(names.contains(&"chord-burst"));
    }

    #[test]
    fn rejects_unbounded_or_out_of_day_event_ranges() {
        assert!(classify(&chart(vec![tap(-1, 0)]), &Config::default()).is_err());
        assert!(classify(
            &chart(vec![tap(MAX_DURATION_MS + 1, 0)]),
            &Config::default()
        )
        .is_err());
    }
}
