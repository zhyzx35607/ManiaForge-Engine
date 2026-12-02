//! Deterministic, explainable feature extraction and pattern labels for mania charts.
use mania_parser::{Chart, HitObject};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BinaryHeap};

pub const MAX_EVENTS: usize = 1_000_000;
pub const MAX_LANES: u8 = 32;
pub const MAX_JSONL_LINE_BYTES: usize = 16 * 1024 * 1024;

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub window_ms: i64,
    pub max_events: usize,
    pub stream_min_nps: f64,
    pub jack_min_ratio: f64,
    pub chord_min_ratio: f64,
    pub hand_alternation_min_ratio: f64,
}
impl Default for Config {
    fn default() -> Self {
        Self {
            window_ms: 500,
            max_events: MAX_EVENTS,
            stream_min_nps: 7.0,
            jack_min_ratio: 0.4,
            chord_min_ratio: 0.2,
            hand_alternation_min_ratio: 0.75,
        }
    }
}
impl Config {
    pub fn validate(&self) -> Result<(), String> {
        if self.window_ms <= 0 {
            return Err("window_ms must be positive".into());
        }
        if self.max_events == 0 || self.max_events > MAX_EVENTS {
            return Err(format!("max_events must be in 1..={MAX_EVENTS}"));
        }
        if !self.stream_min_nps.is_finite() || self.stream_min_nps <= 0.0 {
            return Err("stream_min_nps must be finite and positive".into());
        }
        for (name, value) in [
            ("jack_min_ratio", self.jack_min_ratio),
            ("chord_min_ratio", self.chord_min_ratio),
            (
                "hand_alternation_min_ratio",
                self.hand_alternation_min_ratio,
            ),
        ] {
            if !value.is_finite() || !(0.0..=1.0).contains(&value) {
                return Err(format!("{name} must be finite and in [0, 1]"));
            }
        }
        Ok(())
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct WindowFeatures {
    pub event_range: [usize; 2],
    pub start_time: i64,
    pub end_time: i64,
    pub lane_density_per_second: Vec<f64>,
    pub inter_onset_intervals_ms: Vec<i64>,
    pub mean_inter_onset_ms: f64,
    pub mean_chord_size: f64,
    pub chord_event_ratio: f64,
    pub lane_transition_ratio: f64,
    pub repetition_ratio: f64,
    pub hold_events: usize,
    pub hold_interference_events: usize,
    pub notes_per_second: f64,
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
    pub event_range: [usize; 2],
    pub start_time: i64,
    pub end_time: i64,
    pub labels: Vec<Label>,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Report {
    pub schema_version: u8,
    pub windows: Vec<WindowFeatures>,
    pub segments: Vec<Segment>,
    pub summary: BTreeMap<String, usize>,
}

pub fn analyze(chart: &Chart, config: &Config) -> Result<Report, String> {
    config.validate()?;
    if !(1..=MAX_LANES).contains(&chart.keys) {
        return Err(format!("lane count must be in 1..={MAX_LANES}"));
    }
    if chart.hit_objects.len() > config.max_events {
        return Err(format!(
            "event count exceeds configured limit {}",
            config.max_events
        ));
    }
    for (i, e) in chart.hit_objects.iter().enumerate() {
        if e.column >= chart.keys {
            return Err(format!("event {i} lane is outside chart lane count"));
        }
        if e.end_time < e.time || (!e.is_hold && e.end_time != e.time) {
            return Err(format!("event {i} has invalid time range"));
        }
        if i > 0 && chart.hit_objects[i - 1].time > e.time {
            return Err(format!("events must be ordered by time (event {i})"));
        }
    }
    let windows = extract_windows(&chart.hit_objects, chart.keys, config.window_ms);
    let mut segments = Vec::new();
    let mut summary = BTreeMap::new();
    for w in &windows {
        let mut labels = Vec::new();
        let mut add = |name: &str, value: f64, threshold: f64, feature: &str| {
            let confidence = (value / threshold.max(f64::EPSILON)).min(1.0);
            labels.push(Label {
                name: name.into(),
                confidence,
                evidence: vec![Evidence {
                    feature: feature.into(),
                    value,
                    threshold,
                }],
            });
        };
        let count = w.event_range[1] - w.event_range[0];
        if count >= 4
            && w.notes_per_second >= config.stream_min_nps
            && w.lane_transition_ratio >= 0.5
        {
            add(
                "stream",
                w.notes_per_second,
                config.stream_min_nps,
                "notes_per_second",
            );
        }
        if count >= 3 && w.repetition_ratio >= config.jack_min_ratio {
            add(
                "jack",
                w.repetition_ratio,
                config.jack_min_ratio,
                "repetition_ratio",
            );
        }
        if w.chord_event_ratio >= config.chord_min_ratio {
            add(
                "chord_run",
                w.chord_event_ratio,
                config.chord_min_ratio,
                "chord_event_ratio",
            );
        }
        if count >= 4 && w.lane_transition_ratio >= 0.8 && w.repetition_ratio < 0.5 {
            add(
                "roll",
                w.lane_transition_ratio,
                0.8,
                "lane_transition_ratio",
            );
        }
        if count >= 4
            && w.lane_transition_ratio >= config.hand_alternation_min_ratio
            && w.repetition_ratio < 0.5
        {
            add(
                "hand_alternation",
                w.lane_transition_ratio,
                config.hand_alternation_min_ratio,
                "lane_transition_ratio",
            );
        }
        if labels.is_empty() {
            labels.push(Label {
                name: "mixed".into(),
                confidence: 0.25,
                evidence: vec![Evidence {
                    feature: "event_count".into(),
                    value: count as f64,
                    threshold: 1.0,
                }],
            });
        }
        labels.sort_by(|a, b| a.name.cmp(&b.name));
        for label in &labels {
            *summary.entry(label.name.clone()).or_insert(0) += 1;
        }
        segments.push(Segment {
            event_range: w.event_range,
            start_time: w.start_time,
            end_time: w.end_time,
            labels,
        });
    }
    Ok(Report {
        schema_version: 1,
        windows,
        segments,
        summary,
    })
}

fn extract_windows(events: &[HitObject], keys: u8, width: i64) -> Vec<WindowFeatures> {
    let mut buckets = BTreeMap::<i64, (usize, usize)>::new();
    for (i, e) in events.iter().enumerate() {
        let b = e.time.div_euclid(width);
        buckets
            .entry(b)
            .and_modify(|r| r.1 = i + 1)
            .or_insert((i, i + 1));
    }
    let mut interactions = vec![false; events.len()];
    let mut active = BinaryHeap::<(i64, u8)>::new();
    let mut cursor = 0;
    while cursor < events.len() {
        let time = events[cursor].time;
        while active.peek().is_some_and(|h| h.0 <= time) {
            active.pop();
        }
        let mut end = cursor + 1;
        while end < events.len() && events[end].time == time {
            end += 1;
        }
        for i in cursor..end {
            interactions[i] = active.iter().any(|h| h.1 != events[i].column);
        }
        for e in &events[cursor..end] {
            if e.is_hold && e.end_time > time {
                active.push((e.end_time, e.column));
            }
        }
        cursor = end;
    }
    buckets
        .into_values()
        .map(|(begin, end)| {
            let slice = &events[begin..end];
            let mut occupancy = vec![0usize; keys as usize];
            for e in slice {
                occupancy[e.column as usize] += 1;
            }
            let mut onsets = Vec::new();
            let mut chord_events = 0usize;
            let mut chord_total = 0usize;
            let mut chord_groups = 0usize;
            let mut i = 0;
            while i < slice.len() {
                let mut j = i + 1;
                while j < slice.len() && slice[j].time == slice[i].time {
                    j += 1;
                }
                onsets.push(slice[i].time);
                if j - i > 1 {
                    chord_events += j - i;
                    chord_total += j - i;
                    chord_groups += 1;
                }
                i = j;
            }
            let intervals: Vec<i64> = onsets.windows(2).map(|p| p[1] - p[0]).collect();
            let transitions = slice
                .windows(2)
                .filter(|p| p[0].column != p[1].column)
                .count();
            let repeats = slice
                .windows(2)
                .filter(|p| p[0].column == p[1].column)
                .count();
            let elapsed = slice
                .last()
                .unwrap()
                .time
                .saturating_sub(slice[0].time)
                .max(1);
            WindowFeatures {
                event_range: [begin, end],
                start_time: slice[0].time,
                end_time: slice.last().unwrap().time,
                lane_density_per_second: occupancy
                    .iter()
                    .map(|n| *n as f64 * 1000.0 / elapsed as f64)
                    .collect(),
                mean_inter_onset_ms: intervals.iter().sum::<i64>() as f64
                    / intervals.len().max(1) as f64,
                inter_onset_intervals_ms: intervals,
                mean_chord_size: if chord_groups == 0 {
                    0.0
                } else {
                    chord_total as f64 / chord_groups as f64
                },
                chord_event_ratio: chord_events as f64 / slice.len() as f64,
                lane_transition_ratio: transitions as f64
                    / slice.len().saturating_sub(1).max(1) as f64,
                repetition_ratio: repeats as f64 / slice.len().saturating_sub(1).max(1) as f64,
                hold_events: slice.iter().filter(|e| e.is_hold).count(),
                hold_interference_events: interactions[begin..end].iter().filter(|&&x| x).count(),
                notes_per_second: slice.len() as f64 * 1000.0 / elapsed as f64,
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    fn chart(lanes: &[u8], hold: bool) -> Chart {
        Chart {
            keys: 4,
            hit_objects: lanes
                .iter()
                .enumerate()
                .map(|(i, &column)| {
                    let time = i as i64 * 100;
                    HitObject {
                        time,
                        end_time: if hold && i == 0 { 350 } else { time },
                        column,
                        is_hold: hold && i == 0,
                    }
                })
                .collect(),
            ..Chart::default()
        }
    }
    #[test]
    fn pattern_features_are_bounded_and_repeatable() {
        for (lanes, expected) in [
            (&[0, 1, 2, 3, 0, 1][..], "stream"),
            (&[0, 0, 0, 0][..], "jack"),
        ] {
            let c = chart(lanes, false);
            let a = analyze(
                &c,
                &Config {
                    window_ms: 1000,
                    ..Config::default()
                },
            )
            .unwrap();
            let b = analyze(
                &c,
                &Config {
                    window_ms: 1000,
                    ..Config::default()
                },
            )
            .unwrap();
            assert!(a.summary.contains_key(expected));
            assert_eq!(
                serde_json::to_vec(&a).unwrap(),
                serde_json::to_vec(&b).unwrap()
            );
            assert!(a
                .segments
                .iter()
                .all(|s| s.event_range[0] < s.event_range[1] && s.event_range[1] <= lanes.len()));
        }
    }
    #[test]
    fn malformed_and_oversized_inputs_are_rejected_and_holds_interact() {
        let c = chart(&[0, 1, 2, 3], true);
        let report = analyze(
            &c,
            &Config {
                window_ms: 1000,
                ..Config::default()
            },
        )
        .unwrap();
        assert_eq!(report.windows[0].hold_interference_events, 3);
        assert!(analyze(
            &c,
            &Config {
                max_events: 2,
                ..Config::default()
            }
        )
        .is_err());
        let mut bad = c.clone();
        bad.hit_objects[1].column = 4;
        assert!(analyze(&bad, &Config::default()).is_err());
    }
}
