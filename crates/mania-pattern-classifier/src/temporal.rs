//! Deterministic, explainable pattern extraction for lane-based rhythm charts.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub const MAX_LANES: u8 = 32;
pub const MAX_EVENTS: usize = 1_000_000;
pub const MAX_DURATION_MS: u32 = 24 * 60 * 60 * 1_000;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChartEvent {
    pub time_ms: u32,
    /// Zero-based lane index.
    pub lane: u8,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub duration_ms: Option<u32>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Chart {
    #[serde(rename = "keys", alias = "lane_count")]
    pub lane_count: u8,
    pub events: Vec<ChartEvent>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ChartError {
    InvalidLaneCount(u8),
    TooManyEvents(usize),
    EventOutsideDuration { index: usize, time_ms: u32 },
    InvalidLane { index: usize, lane: u8 },
    EventsNotOrdered { index: usize },
}

impl std::fmt::Display for ChartError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::InvalidLaneCount(n) => {
                write!(f, "lane count must be in 1..={MAX_LANES}, got {n}")
            }
            Self::TooManyEvents(n) => write!(f, "event count {n} exceeds limit {MAX_EVENTS}"),
            Self::EventOutsideDuration { index, time_ms } => write!(
                f,
                "event {index} at {time_ms} ms exceeds chart duration limit"
            ),
            Self::InvalidLane { index, lane } => {
                write!(f, "event {index} uses lane {lane} outside chart")
            }
            Self::EventsNotOrdered { index } => write!(
                f,
                "events must be ordered by nondecreasing time (event {index})"
            ),
        }
    }
}

impl std::error::Error for ChartError {}

impl Chart {
    pub fn validate(&self) -> Result<(), ChartError> {
        if self.lane_count == 0 || self.lane_count > MAX_LANES {
            return Err(ChartError::InvalidLaneCount(self.lane_count));
        }
        if self.events.len() > MAX_EVENTS {
            return Err(ChartError::TooManyEvents(self.events.len()));
        }
        let mut previous = 0;
        for (index, event) in self.events.iter().enumerate() {
            if event.time_ms > MAX_DURATION_MS {
                return Err(ChartError::EventOutsideDuration {
                    index,
                    time_ms: event.time_ms,
                });
            }
            if event.lane >= self.lane_count {
                return Err(ChartError::InvalidLane {
                    index,
                    lane: event.lane,
                });
            }
            if index > 0 && event.time_ms < previous {
                return Err(ChartError::EventsNotOrdered { index });
            }
            previous = event.time_ms;
        }
        Ok(())
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct FeatureSummary {
    pub event_count: usize,
    pub duration_ms: u32,
    pub lane_density_per_second: Vec<f64>,
    pub mean_inter_onset_ms: Option<f64>,
    pub median_inter_onset_ms: Option<f64>,
    pub hand_balance: f64,
    pub chord_count: usize,
    pub maximum_chord_size: usize,
}

pub fn extract_features(chart: &Chart) -> Result<FeatureSummary, ChartError> {
    chart.validate()?;
    let duration = chart.events.last().map_or(0, |event| event.time_ms);
    let mut lane_counts = vec![0usize; chart.lane_count as usize];
    let mut onset_times = Vec::new();
    let mut chord_count = 0;
    let mut max_chord = 0;
    let mut left = 0usize;
    let mut right = 0usize;
    let mut i = 0;
    while i < chart.events.len() {
        let time = chart.events[i].time_ms;
        let start = i;
        while i < chart.events.len() && chart.events[i].time_ms == time {
            let lane = chart.events[i].lane as usize;
            lane_counts[lane] += 1;
            if lane < chart.lane_count as usize / 2 {
                left += 1;
            } else {
                right += 1;
            }
            i += 1;
        }
        let chord = i - start;
        if chord > 1 {
            chord_count += 1;
        }
        max_chord = max_chord.max(chord);
        onset_times.push(time);
    }
    let intervals: Vec<u32> = onset_times
        .windows(2)
        .map(|pair| pair[1] - pair[0])
        .collect();
    let mean = (!intervals.is_empty())
        .then(|| intervals.iter().map(|&x| x as f64).sum::<f64>() / intervals.len() as f64);
    let median = if intervals.is_empty() {
        None
    } else {
        let mut sorted = intervals;
        sorted.sort_unstable();
        let n = sorted.len();
        Some(if n.is_multiple_of(2) {
            (sorted[n / 2 - 1] as f64 + sorted[n / 2] as f64) / 2.0
        } else {
            sorted[n / 2] as f64
        })
    };
    let secs = (duration as f64 / 1_000.0).max(1.0);
    let lane_density_per_second = lane_counts.into_iter().map(|n| n as f64 / secs).collect();
    let total = left + right;
    let hand_balance = if total == 0 {
        0.5
    } else {
        left.min(right) as f64 / total as f64
    };
    Ok(FeatureSummary {
        event_count: chart.events.len(),
        duration_ms: duration,
        lane_density_per_second,
        mean_inter_onset_ms: mean,
        median_inter_onset_ms: median,
        hand_balance,
        chord_count,
        maximum_chord_size: max_chord,
    })
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ClassifierConfig {
    pub stream_max_interval_ms: u32,
    pub stream_min_events: usize,
    pub jack_max_interval_ms: u32,
    pub jack_min_repeats: usize,
    pub roll_max_interval_ms: u32,
    pub roll_min_events: usize,
    pub hand_change_min_events: usize,
    pub hand_change_min_switches: usize,
    pub hand_change_min_interval_ms: u32,
}

impl Default for ClassifierConfig {
    fn default() -> Self {
        Self {
            stream_max_interval_ms: 180,
            stream_min_events: 4,
            jack_max_interval_ms: 180,
            jack_min_repeats: 3,
            roll_max_interval_ms: 180,
            roll_min_events: 4,
            hand_change_min_events: 6,
            hand_change_min_switches: 3,
            hand_change_min_interval_ms: 80,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PatternClass {
    Stream,
    Jack,
    Roll,
    HandChange,
}

impl PatternClass {
    pub fn id(self) -> &'static str {
        match self {
            Self::Stream => "stream.v1",
            Self::Jack => "jack.v1",
            Self::Roll => "roll.v1",
            Self::HandChange => "hand_change.v1",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct EvidenceInterval {
    pub start_ms: u32,
    pub end_ms: u32,
    pub event_count: usize,
    pub confidence: f64,
    pub explanation: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Classification {
    pub class: PatternClass,
    pub id: String,
    pub confidence: f64,
    pub evidence: Vec<EvidenceInterval>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ClassificationReport {
    pub schema_version: u32,
    pub features: FeatureSummary,
    pub classifications: Vec<Classification>,
}

pub fn classify(
    chart: &Chart,
    config: &ClassifierConfig,
) -> Result<ClassificationReport, ChartError> {
    let features = extract_features(chart)?;
    let mut groups: BTreeMap<u32, Vec<&ChartEvent>> = BTreeMap::new();
    for event in &chart.events {
        groups.entry(event.time_ms).or_default().push(event);
    }
    let mut by_lane: Vec<Vec<&ChartEvent>> = vec![Vec::new(); chart.lane_count as usize];
    for event in &chart.events {
        by_lane[event.lane as usize].push(event);
    }
    let mut found: BTreeMap<PatternClass, Vec<EvidenceInterval>> = BTreeMap::new();

    for lane_events in &by_lane {
        add_runs(
            &mut found,
            PatternClass::Jack,
            lane_events,
            config.jack_max_interval_ms,
            config.jack_min_repeats,
            true,
            "Repeated notes on the same lane within the configured jack interval.",
        );
    }
    let onsets: Vec<u32> = groups.keys().copied().collect();
    let mut stream = Vec::new();
    for pair in onsets.windows(2) {
        if pair[1] - pair[0] <= config.stream_max_interval_ms {
            stream.push(pair[0]);
        } else {
            flush_temporal(
                &mut found,
                &mut stream,
                config.stream_min_events,
                "stream",
                config.stream_max_interval_ms,
            );
        }
    }
    if let Some(&last) = onsets.last() {
        if stream.last().copied() != Some(last) {
            stream.push(last);
        }
    }
    flush_temporal(
        &mut found,
        &mut stream,
        config.stream_min_events,
        "stream",
        config.stream_max_interval_ms,
    );

    let mut roll_events = Vec::new();
    for lane_events in &by_lane {
        for event in lane_events {
            roll_events.push((event.time_ms, event.lane));
        }
    }
    roll_events.sort_unstable();
    let mut roll_start = 0;
    while roll_start < roll_events.len() {
        let mut end = roll_start + 1;
        while end < roll_events.len()
            && roll_events[end].0 - roll_events[end - 1].0 <= config.roll_max_interval_ms
        {
            end += 1;
        }
        if end - roll_start >= config.roll_min_events {
            let slice = &roll_events[roll_start..end];
            let unique_lanes: std::collections::BTreeSet<u8> =
                slice.iter().map(|item| item.1).collect();
            if unique_lanes.len() > 1 {
                found
                    .entry(PatternClass::Roll)
                    .or_default()
                    .push(make_evidence(
                        slice[0].0,
                        slice[slice.len() - 1].0,
                        slice.len(),
                        (slice.len() as f64 / (config.roll_min_events as f64 * 2.0)).min(1.0),
                        "Rapid notes alternate across multiple lanes.",
                    ));
            }
        }
        roll_start = end;
    }

    let mut switches = 0;
    let mut last_hand = None;
    for event in &chart.events {
        let hand = event.lane >= chart.lane_count / 2;
        if let Some(previous) = last_hand {
            if previous != hand {
                switches += 1;
            }
        }
        last_hand = Some(hand);
    }
    if chart.events.len() >= config.hand_change_min_events
        && switches >= config.hand_change_min_switches
    {
        found
            .entry(PatternClass::HandChange)
            .or_default()
            .push(make_evidence(
                chart.events[0].time_ms,
                chart.events[chart.events.len() - 1].time_ms,
                chart.events.len(),
                (switches as f64 / (config.hand_change_min_switches as f64 * 2.0)).min(1.0),
                "Lane sequence crosses between left and right hands repeatedly.",
            ));
    }
    let classifications = found
        .into_iter()
        .map(|(class, evidence)| {
            let confidence = evidence
                .iter()
                .map(|item| item.confidence)
                .fold(0.0, f64::max);
            Classification {
                class,
                id: class.id().to_owned(),
                confidence,
                evidence,
            }
        })
        .collect();
    Ok(ClassificationReport {
        schema_version: 1,
        features,
        classifications,
    })
}

fn add_runs(
    found: &mut BTreeMap<PatternClass, Vec<EvidenceInterval>>,
    class: PatternClass,
    events: &[&ChartEvent],
    max_interval: u32,
    min_count: usize,
    same_lane: bool,
    reason: &str,
) {
    let mut start = 0;
    while start < events.len() {
        let mut end = start + 1;
        while end < events.len()
            && events[end].time_ms - events[end - 1].time_ms <= max_interval
            && (!same_lane || events[end].lane == events[end - 1].lane)
        {
            end += 1;
        }
        if end - start >= min_count {
            found.entry(class).or_default().push(make_evidence(
                events[start].time_ms,
                events[end - 1].time_ms,
                end - start,
                ((end - start) as f64 / (min_count as f64 * 2.0)).min(1.0),
                reason,
            ));
        }
        start = end;
    }
}

fn flush_temporal(
    found: &mut BTreeMap<PatternClass, Vec<EvidenceInterval>>,
    times: &mut Vec<u32>,
    min_count: usize,
    _kind: &str,
    _max_interval: u32,
) {
    if times.len() >= min_count {
        let count = times.len();
        found
            .entry(PatternClass::Stream)
            .or_default()
            .push(make_evidence(
                times[0],
                times[count - 1],
                count,
                (count as f64 / (min_count as f64 * 2.0)).min(1.0),
                "Consecutive onsets meet the configured stream interval.",
            ));
    }
    times.clear();
}

fn make_evidence(
    start_ms: u32,
    end_ms: u32,
    event_count: usize,
    confidence: f64,
    explanation: &str,
) -> EvidenceInterval {
    EvidenceInterval {
        start_ms,
        end_ms,
        event_count,
        confidence,
        explanation: explanation.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracts_features_and_overlapping_classes() {
        let chart = Chart {
            lane_count: 4,
            events: vec![
                ChartEvent {
                    time_ms: 0,
                    lane: 0,
                    duration_ms: None,
                },
                ChartEvent {
                    time_ms: 100,
                    lane: 0,
                    duration_ms: None,
                },
                ChartEvent {
                    time_ms: 200,
                    lane: 0,
                    duration_ms: None,
                },
                ChartEvent {
                    time_ms: 300,
                    lane: 0,
                    duration_ms: None,
                },
                ChartEvent {
                    time_ms: 400,
                    lane: 3,
                    duration_ms: None,
                },
            ],
        };
        let report = classify(&chart, &ClassifierConfig::default()).unwrap();
        assert_eq!(report.features.mean_inter_onset_ms, Some(100.0));
        assert!(report
            .classifications
            .iter()
            .any(|c| c.class == PatternClass::Jack));
        assert!(report
            .classifications
            .iter()
            .any(|c| c.class == PatternClass::Stream));
    }

    #[test]
    fn validates_order_and_accepts_empty_chart() {
        let empty = Chart {
            lane_count: 4,
            events: vec![],
        };
        assert!(classify(&empty, &ClassifierConfig::default())
            .unwrap()
            .classifications
            .is_empty());
        let malformed = Chart {
            lane_count: 4,
            events: vec![
                ChartEvent {
                    time_ms: 2,
                    lane: 0,
                    duration_ms: None,
                },
                ChartEvent {
                    time_ms: 1,
                    lane: 0,
                    duration_ms: None,
                },
            ],
        };
        assert!(matches!(
            malformed.validate(),
            Err(ChartError::EventsNotOrdered { index: 1 })
        ));
    }

    #[test]
    fn thresholds_are_inclusive() {
        let chart = Chart {
            lane_count: 4,
            events: (0..4)
                .map(|n| ChartEvent {
                    time_ms: n * 180,
                    lane: (n % 4) as u8,
                    duration_ms: None,
                })
                .collect(),
        };
        assert!(classify(&chart, &ClassifierConfig::default())
            .unwrap()
            .classifications
            .iter()
            .any(|c| c.class == PatternClass::Stream));
    }
}
