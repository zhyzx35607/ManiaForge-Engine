//! Deterministic windowed osu!mania note-pattern features.
use mania_parser::{Chart, HitObject};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct ExtractionConfig {
    pub lane_count: u8,
    pub window_ms: i64,
    /// Percentage of the window width that adjacent windows overlap, in 0..100.
    pub overlap_percent: u8,
}

impl Default for ExtractionConfig {
    fn default() -> Self {
        Self {
            lane_count: 4,
            window_ms: 1000,
            overlap_percent: 0,
        }
    }
}

impl ExtractionConfig {
    pub fn validate(&self) -> Result<(), String> {
        if !(1..=32).contains(&self.lane_count) {
            return Err("lane_count must be in 1..=32".into());
        }
        if self.window_ms <= 0 {
            return Err("window_ms must be positive".into());
        }
        if self.overlap_percent >= 100 {
            return Err("overlap_percent must be in 0..100".into());
        }
        Ok(())
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct FeatureVector {
    pub event_range: [usize; 2],
    pub source_offset_ms: [i64; 2],
    pub lane_density_per_second: Vec<f64>,
    pub chord_size_mean: f64,
    pub chord_size_max: usize,
    pub hand_transition_ratio: f64,
    pub stream_intervals_ms: Vec<i64>,
    pub jack_runs: usize,
    pub longest_jack_run: usize,
    pub burst_boundaries_ms: Vec<i64>,
    pub hold_events: usize,
    pub mine_events: usize,
    pub hold_interference_events: usize,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct ExtractionWarning {
    pub code: String,
    pub message: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct ExtractionReport {
    pub schema_version: u8,
    pub source: String,
    pub features: Vec<FeatureVector>,
    pub warnings: Vec<ExtractionWarning>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NoteEvent {
    pub time: i64,
    pub end_time: i64,
    pub lane: u8,
    pub kind: NoteKind,
    pub source_offset: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NoteKind {
    Tap,
    Hold,
    Mine,
}

pub fn extract(
    chart: &Chart,
    config: &ExtractionConfig,
    source: impl Into<String>,
) -> Result<ExtractionReport, String> {
    config.validate()?;
    if chart.keys != config.lane_count {
        return Err(format!(
            "configured lane_count {} does not match chart lane count {}",
            config.lane_count, chart.keys
        ));
    }
    let events: Vec<_> = chart
        .hit_objects
        .iter()
        .enumerate()
        .map(|(source_offset, object)| NoteEvent {
            time: object.time,
            end_time: object.end_time,
            lane: object.column,
            kind: if object.is_hold {
                NoteKind::Hold
            } else {
                NoteKind::Tap
            },
            source_offset,
        })
        .collect();
    extract_events(&events, config, source, chart.warnings.clone())
}

pub fn extract_events(
    events: &[NoteEvent],
    config: &ExtractionConfig,
    source: impl Into<String>,
    mut warnings: Vec<String>,
) -> Result<ExtractionReport, String> {
    config.validate()?;
    let mut previous = None;
    for (i, event) in events.iter().enumerate() {
        if event.lane >= config.lane_count {
            return Err(format!("event {i} lane is outside configured lane count"));
        }
        if event.end_time < event.time
            || (event.kind != NoteKind::Hold && event.end_time != event.time)
        {
            return Err(format!("event {i} has invalid time range"));
        }
        if previous.is_some_and(|time| time > event.time) {
            return Err(format!("events must be ordered by time (event {i})"));
        }
        previous = Some(event.time);
    }
    let grouped: Vec<_> = events
        .iter()
        .enumerate()
        .filter(|(_, event)| event.kind != NoteKind::Mine)
        .collect();
    let mines: Vec<_> = events
        .iter()
        .enumerate()
        .filter(|(_, event)| event.kind == NoteKind::Mine)
        .collect();
    if grouped.len() != events.len() {
        warnings.push(
            "mines are counted and reported but excluded from note density and pattern features"
                .into(),
        );
    }
    let window = config.window_ms;
    let step = (window as i128 * i128::from(100 - config.overlap_percent) / 100).max(1) as i64;
    let mut features = Vec::new();
    let mut hold_cursor = 0;
    let mut active_holds = Vec::<&NoteEvent>::new();
    if let (Some(first), Some(last)) = (events.first(), events.last()) {
        let mut start = first.time.div_euclid(step) * step;
        let final_time = last.time;
        while start <= final_time {
            let end = start.saturating_add(window);
            let begin = grouped.partition_point(|(_, event)| event.time < start);
            let finish = grouped.partition_point(|(_, event)| event.time < end);
            let mine_begin = mines.partition_point(|(_, event)| event.time < start);
            let mine_finish = mines.partition_point(|(_, event)| event.time < end);
            while hold_cursor < grouped.len() && grouped[hold_cursor].1.time < end {
                let event = grouped[hold_cursor].1;
                if event.kind == NoteKind::Hold && event.end_time > start {
                    active_holds.push(event);
                }
                hold_cursor += 1;
            }
            active_holds.retain(|hold| hold.end_time > start);
            if begin < finish || mine_begin < mine_finish {
                let source_range = if begin < finish {
                    [
                        grouped[begin].1.source_offset,
                        grouped[finish - 1].1.source_offset + 1,
                    ]
                } else {
                    [
                        mines[mine_begin].1.source_offset,
                        mines[mine_finish - 1].1.source_offset + 1,
                    ]
                };
                features.push(feature_for_window(
                    &grouped[begin..finish],
                    mine_finish - mine_begin,
                    &active_holds,
                    start,
                    end,
                    config.lane_count,
                    source_range,
                ));
            }
            if start > i64::MAX - step {
                break;
            }
            start += step;
        }
    }
    Ok(ExtractionReport {
        schema_version: 1,
        source: source.into(),
        features,
        warnings: warnings
            .into_iter()
            .map(|message| ExtractionWarning {
                code: "source_warning".into(),
                message,
            })
            .collect(),
    })
}

fn feature_for_window(
    slice: &[(usize, &NoteEvent)],
    mines: usize,
    active_holds: &[&NoteEvent],
    start: i64,
    end: i64,
    lanes: u8,
    source_range: [usize; 2],
) -> FeatureVector {
    let mut counts = vec![0usize; lanes as usize];
    let mut onsets = Vec::new();
    let mut chord_sizes = Vec::new();
    let mut cursor = 0;
    while cursor < slice.len() {
        let time = slice[cursor].1.time;
        let mut next = cursor + 1;
        while next < slice.len() && slice[next].1.time == time {
            next += 1;
        }
        onsets.push(time);
        chord_sizes.push(next - cursor);
        for (_, event) in &slice[cursor..next] {
            counts[event.lane as usize] += 1;
        }
        cursor = next;
    }
    let intervals: Vec<_> = onsets.windows(2).map(|pair| pair[1] - pair[0]).collect();
    let mut hand_changes = 0usize;
    let mut hand_pairs = 0usize;
    let lanes_per_hand = (lanes as usize).div_ceil(2);
    let mut consecutive_lane = None;
    let mut run = 0usize;
    let mut longest_run = 0usize;
    let mut jack_runs = 0usize;
    for (_, event) in slice {
        if let Some(previous_lane) = consecutive_lane {
            if previous_lane == event.lane {
                run += 1;
            } else {
                if run >= 2 {
                    jack_runs += 1;
                }
                longest_run = longest_run.max(run);
                run = 1;
            }
            if ((previous_lane as usize) < lanes_per_hand)
                != ((event.lane as usize) < lanes_per_hand)
            {
                hand_changes += 1;
            }
            hand_pairs += 1;
        } else {
            run = 1;
        }
        consecutive_lane = Some(event.lane);
    }
    if run >= 2 {
        jack_runs += 1;
    }
    longest_run = longest_run.max(run);
    let mut burst_boundaries = Vec::new();
    for (index, pair) in intervals.windows(2).enumerate() {
        if (pair[0] <= 125 && pair[1] > 125) || (pair[0] > 125 && pair[1] <= 125) {
            burst_boundaries.push(onsets[index + 2]);
        }
    }
    let hold_interference_events = slice
        .iter()
        .filter(|(_, event)| {
            active_holds.iter().any(|hold| {
                hold.lane != event.lane && hold.time < event.time && hold.end_time > event.time
            })
        })
        .count();
    FeatureVector {
        event_range: source_range,
        source_offset_ms: [start, end],
        lane_density_per_second: counts
            .iter()
            .map(|count| *count as f64 * 1000.0 / (end - start) as f64)
            .collect(),
        chord_size_mean: chord_sizes.iter().sum::<usize>() as f64 / chord_sizes.len().max(1) as f64,
        chord_size_max: chord_sizes.into_iter().max().unwrap_or(0),
        hand_transition_ratio: hand_changes as f64 / hand_pairs.max(1) as f64,
        stream_intervals_ms: intervals,
        jack_runs,
        longest_jack_run: longest_run,
        burst_boundaries_ms: burst_boundaries,
        hold_events: slice
            .iter()
            .filter(|(_, event)| event.kind == NoteKind::Hold)
            .count(),
        mine_events: mines,
        hold_interference_events,
    }
}

/// Converts parser objects to the common event form while retaining source-order offsets.
pub fn events_from_chart(chart: &Chart) -> Vec<NoteEvent> {
    chart
        .hit_objects
        .iter()
        .enumerate()
        .map(|(source_offset, object): (usize, &HitObject)| NoteEvent {
            time: object.time,
            end_time: object.end_time,
            lane: object.column,
            kind: if object.is_hold {
                NoteKind::Hold
            } else {
                NoteKind::Tap
            },
            source_offset,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reports_chords_jacks_holds_mines_and_repeatable_windows() {
        let events = vec![
            NoteEvent {
                time: 0,
                end_time: 300,
                lane: 0,
                kind: NoteKind::Hold,
                source_offset: 10,
            },
            NoteEvent {
                time: 0,
                end_time: 0,
                lane: 2,
                kind: NoteKind::Tap,
                source_offset: 11,
            },
            NoteEvent {
                time: 100,
                end_time: 100,
                lane: 1,
                kind: NoteKind::Tap,
                source_offset: 12,
            },
            NoteEvent {
                time: 200,
                end_time: 200,
                lane: 1,
                kind: NoteKind::Tap,
                source_offset: 13,
            },
            NoteEvent {
                time: 250,
                end_time: 250,
                lane: 3,
                kind: NoteKind::Mine,
                source_offset: 14,
            },
        ];
        let config = ExtractionConfig {
            window_ms: 500,
            ..ExtractionConfig::default()
        };
        let first = extract_events(&events, &config, "fixture", Vec::new()).unwrap();
        let second = extract_events(&events, &config, "fixture", Vec::new()).unwrap();
        assert_eq!(
            serde_json::to_vec(&first).unwrap(),
            serde_json::to_vec(&second).unwrap()
        );
        let feature = &first.features[0];
        assert_eq!(feature.chord_size_max, 2);
        assert_eq!(feature.hold_events, 1);
        assert_eq!(feature.mine_events, 1);
        assert!(feature.hold_interference_events >= 1);
        assert_eq!(feature.longest_jack_run, 2);
        let mine_only = extract_events(&events[4..], &config, "mine-fixture", Vec::new()).unwrap();
        assert_eq!(mine_only.features.len(), 1);
        assert_eq!(mine_only.features[0].mine_events, 1);
        assert_eq!(mine_only.features[0].chord_size_mean, 0.0);
    }
}
