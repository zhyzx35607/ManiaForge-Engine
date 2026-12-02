use mania_parser::{Chart, HitObject};
use serde::{Deserialize, Serialize};
use std::cmp::Reverse;
use std::collections::btree_map::Entry;
use std::collections::{BTreeMap, BinaryHeap};

pub const SCHEMA_VERSION: u8 = 1;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Config {
    pub window_ms: i64,
    pub minimum_stream_nps: f64,
    pub minimum_jack_ratio: f64,
    pub minimum_chord_ratio: f64,
    pub minimum_confidence: f64,
    pub minimum_hold_interactions: usize,
    pub minimum_jump_size: usize,
    pub minimum_roll_transitions: usize,
    pub minimum_hand_lock_ratio: f64,
    pub minimum_lane_transitions: usize,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            window_ms: 500,
            minimum_stream_nps: 7.0,
            minimum_jack_ratio: 0.4,
            minimum_chord_ratio: 0.2,
            minimum_confidence: 0.35,
            minimum_hold_interactions: 1,
            minimum_jump_size: 2,
            minimum_roll_transitions: 3,
            minimum_hand_lock_ratio: 0.6,
            minimum_lane_transitions: 3,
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
        for (name, value) in [
            ("minimum_stream_nps", self.minimum_stream_nps),
            ("minimum_jack_ratio", self.minimum_jack_ratio),
            ("minimum_chord_ratio", self.minimum_chord_ratio),
            ("minimum_confidence", self.minimum_confidence),
            ("minimum_hand_lock_ratio", self.minimum_hand_lock_ratio),
        ] {
            if !value.is_finite() || (name != "minimum_stream_nps" && !(0.0..=1.0).contains(&value))
            {
                return Err(format!("{name} must be finite and in [0, 1]"));
            }
            if name == "minimum_stream_nps" && value <= 0.0 {
                return Err("minimum_stream_nps must be positive".into());
            }
        }
        Ok(())
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct WindowFeatures {
    pub start_time: i64,
    pub end_time: i64,
    pub event_indices: Vec<usize>,
    pub lane_occupancy: Vec<usize>,
    pub intervals_ms: Vec<i64>,
    pub mean_inter_onset_ms: f64,
    pub chord_events: usize,
    pub mean_chord_size: f64,
    pub hold_events: usize,
    pub hold_interactions: usize,
    pub alternation_ratio: f64,
    pub hand_alternation_ratio: f64,
    pub repeated_lane_ratio: f64,
    pub notes_per_second: f64,
    pub jump_events: usize,
    pub roll_transitions: usize,
    pub hand_lock_ratio: f64,
    pub lane_transitions: usize,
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
    if chart.hit_objects.iter().any(|o| {
        o.column >= chart.keys || o.end_time < o.time || (!o.is_hold && o.end_time != o.time)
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
    let windows = extract_windows(&chart.hit_objects, chart.keys, config.window_ms);
    let mut raw = Vec::new();
    for (i, feature) in windows.iter().enumerate() {
        let mut labels = Vec::new();
        let chord_ratio = feature.chord_events as f64 / feature.event_indices.len().max(1) as f64;
        let jack = feature.repeated_lane_ratio;
        if feature.event_indices.len() >= 3 && jack >= config.minimum_jack_ratio {
            labels.push(label(
                "jack",
                jack,
                "repeated_lane_ratio",
                jack,
                config.minimum_jack_ratio,
            ));
        }
        if feature.notes_per_second >= config.minimum_stream_nps
            && feature.alternation_ratio >= 0.5
            && chord_ratio < 0.5
        {
            labels.push(label(
                "stream",
                (feature.notes_per_second / (config.minimum_stream_nps * 1.5)).min(1.0)
                    * feature.alternation_ratio,
                "notes_per_second",
                feature.notes_per_second,
                config.minimum_stream_nps,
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
        if feature.event_indices.len() >= 4
            && feature.hand_alternation_ratio >= 0.75
            && feature.notes_per_second >= config.minimum_stream_nps
        {
            labels.push(label(
                "handstream",
                feature.hand_alternation_ratio,
                "hand_alternation_ratio",
                feature.hand_alternation_ratio,
                0.75,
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
        if feature.notes_per_second >= config.minimum_stream_nps * 1.5
            && feature.event_indices.len() >= 4
        {
            labels.push(label(
                "dense-transition",
                (feature.notes_per_second / (config.minimum_stream_nps * 2.0)).min(1.0),
                "notes_per_second",
                feature.notes_per_second,
                config.minimum_stream_nps * 1.5,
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
        feature_version: 1,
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

fn extract_windows(events: &[HitObject], keys: u8, width: i64) -> Vec<WindowFeatures> {
    if events.is_empty() {
        return Vec::new();
    }
    let mut buckets = BTreeMap::<i64, (usize, usize)>::new();
    for (index, event) in events.iter().enumerate() {
        let bucket = event.time.div_euclid(width);
        match buckets.entry(bucket) {
            Entry::Vacant(entry) => {
                entry.insert((index, index + 1));
            }
            Entry::Occupied(mut entry) => entry.get_mut().1 = index + 1,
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
    for (bucket, (begin, cursor)) in buckets {
        let slice = &events[begin..cursor];
        let start = bucket.saturating_mul(width);
        let end = start.saturating_add(width);
        let mut occupancy = vec![0; usize::from(keys)];
        let mut chord_events = 0;
        let mut chord_sum = 0usize;
        let mut chord_groups = 0usize;
        let mut p = 0;
        while p < slice.len() {
            let mut q = p + 1;
            while q < slice.len() && slice[q].time == slice[p].time {
                q += 1;
            }
            if q - p > 1 {
                chord_events += q - p;
                chord_sum += q - p;
                chord_groups += 1;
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
        let intervals: Vec<i64> = slice
            .windows(2)
            .map(|pair| pair[1].time.saturating_sub(pair[0].time))
            .collect();
        let alternations = slice
            .windows(2)
            .filter(|pair| pair[0].column != pair[1].column)
            .count();
        let midpoint = usize::from(keys).div_ceil(2);
        let hand_alternations = slice
            .windows(2)
            .filter(|pair| {
                (usize::from(pair[0].column) < midpoint) != (usize::from(pair[1].column) < midpoint)
            })
            .count();
        let repetitions = slice
            .windows(2)
            .filter(|pair| pair[0].column == pair[1].column)
            .count();
        let mut jump_events = 0;
        let mut group_start = 0;
        while group_start < slice.len() {
            let mut group_end = group_start + 1;
            while group_end < slice.len() && slice[group_end].time == slice[group_start].time {
                group_end += 1;
            }
            if group_end - group_start >= 2 {
                jump_events += 1;
            }
            group_start = group_end;
        }
        let roll_transitions = slice
            .windows(2)
            .filter(|pair| pair[0].column != pair[1].column && pair[1].time - pair[0].time <= 180)
            .count();
        let hand_lock_transitions = slice
            .windows(2)
            .filter(|pair| {
                pair[0].column != pair[1].column
                    && (pair[0].column < keys / 2) == (pair[1].column < keys / 2)
            })
            .count();
        let elapsed = slice
            .last()
            .unwrap()
            .time
            .saturating_sub(slice[0].time)
            .max(1);
        result.push(WindowFeatures {
            start_time: slice[0].time,
            end_time: end.min(slice.last().unwrap().time.saturating_add(1)),
            event_indices: (begin..cursor).collect(),
            lane_occupancy: occupancy,
            intervals_ms: intervals.clone(),
            mean_inter_onset_ms: intervals.iter().sum::<i64>() as f64
                / intervals.len().max(1) as f64,
            chord_events,
            mean_chord_size: if chord_events > 0 {
                chord_sum as f64 / chord_groups as f64
            } else {
                0.0
            },
            hold_events,
            hold_interactions,
            alternation_ratio: alternations as f64 / (slice.len().saturating_sub(1).max(1) as f64),
            hand_alternation_ratio: hand_alternations as f64
                / (slice.len().saturating_sub(1).max(1) as f64),
            repeated_lane_ratio: repetitions as f64 / (slice.len().saturating_sub(1).max(1) as f64),
            notes_per_second: slice.len() as f64 * 1000.0 / elapsed as f64,
            jump_events,
            roll_transitions,
            hand_lock_ratio: hand_lock_transitions as f64
                / slice.len().saturating_sub(1).max(1) as f64,
            lane_transitions: alternations,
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
            segment.end_time == feature.start_time
                && segment
                    .labels
                    .iter()
                    .map(|item| item.name.as_str())
                    .eq(names.iter().copied())
        });
        if compatible {
            let segment = segments.last_mut().unwrap();
            segment.end_time = feature.end_time;
            segment.event_range[1] = feature.event_indices.last().unwrap() + 1;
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
                ambiguous: labels.len() > 1,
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
        let input = chart(vec![tap(0, 0), tap(1_000_000_000, 1)]);
        let output = classify(&input, &Config::default()).unwrap();
        assert_eq!(output.windows.len(), 2);
        assert_eq!(output.segments.len(), 2);
    }
}
