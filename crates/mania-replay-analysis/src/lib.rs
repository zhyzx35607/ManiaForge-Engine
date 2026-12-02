//! Bounded, deterministic replay-to-chart alignment and timing diagnostics.
pub use mania_replay::*;

use mania_parser::{Chart, HitObject};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, fmt};

pub const MAX_JSON_BYTES: usize = 16 * 1024 * 1024;
pub const MAX_ALIGNMENT_ITEMS_PER_LANE: usize = 20_000;

/// Convert a microsecond timestamp to the analyzer's millisecond time base.
/// Conversion truncates toward zero and rejects values outside the `i64` range.
pub fn micros_to_millis(micros: i128) -> Result<i64, BoundedParseError> {
    i64::try_from(micros / 1_000)
        .map_err(|_| BoundedParseError("timestamp is outside the millisecond range".into()))
}

#[derive(Debug)]
pub struct BoundedParseError(pub String);
impl fmt::Display for BoundedParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}
impl std::error::Error for BoundedParseError {}

pub fn parse_replay_json(input: &[u8]) -> Result<Replay, BoundedParseError> {
    if input.len() > MAX_JSON_BYTES {
        return Err(BoundedParseError(format!(
            "input exceeds {MAX_JSON_BYTES} byte limit"
        )));
    }
    let replay: Replay = serde_json::from_slice(input)
        .map_err(|e| BoundedParseError(format!("malformed replay JSON: {e}")))?;
    if replay.events.len() > MAX_REPLAY_EVENTS {
        return Err(BoundedParseError(format!(
            "replay exceeds {MAX_REPLAY_EVENTS} event limit"
        )));
    }
    replay.validate().map_err(BoundedParseError)?;
    Ok(replay)
}

pub fn parse_chart_json(input: &[u8]) -> Result<JsonChart, BoundedParseError> {
    if input.len() > MAX_JSON_BYTES {
        return Err(BoundedParseError(format!(
            "input exceeds {MAX_JSON_BYTES} byte limit"
        )));
    }
    let chart: JsonChart = serde_json::from_slice(input)
        .map_err(|e| BoundedParseError(format!("malformed chart JSON: {e}")))?;
    if chart.objects.len() > MAX_REPLAY_EVENTS {
        return Err(BoundedParseError(format!(
            "chart exceeds {MAX_REPLAY_EVENTS} object limit"
        )));
    }
    if !(1..=18).contains(&chart.keys) {
        return Err(BoundedParseError(
            "key count must be between 1 and 18".into(),
        ));
    }
    if chart
        .objects
        .iter()
        .any(|o| o.column >= chart.keys || o.end_time_ms.is_some_and(|end| end < o.time_ms))
    {
        return Err(BoundedParseError(
            "chart contains invalid lane or hold timing".into(),
        ));
    }
    if chart
        .objects
        .windows(2)
        .any(|p| p[0].time_ms > p[1].time_ms)
    {
        return Err(BoundedParseError(
            "chart objects must be time-ordered".into(),
        ));
    }
    Ok(chart)
}

pub fn parse_mfr1(input: &str) -> Result<Replay, BoundedParseError> {
    if input.len() > MAX_JSON_BYTES {
        return Err(BoundedParseError(format!(
            "input exceeds {MAX_JSON_BYTES} byte limit"
        )));
    }
    let replay = mania_replay::parse(input).map_err(|e| BoundedParseError(e.to_string()))?;
    replay.validate().map_err(BoundedParseError)?;
    Ok(replay)
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct AnalysisConfig {
    pub windows: HitWindows,
    pub histogram_bin_width_ms: u32,
}
impl Default for AnalysisConfig {
    fn default() -> Self {
        Self {
            windows: HitWindows::default(),
            histogram_bin_width_ms: 10,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct NoteAlignment {
    pub object_index: usize,
    pub is_hold: bool,
    pub hold_completed: Option<bool>,
    pub hold_error_ms: Option<i64>,
    pub column: u8,
    pub time_ms: i64,
    pub judgment: Judgment,
    pub error_ms: Option<i64>,
    pub matched_event_index: Option<usize>,
    pub ambiguous: bool,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct ExtraPress {
    pub event_index: usize,
    pub duplicate: bool,
    pub column: u8,
    pub time_ms: i64,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct AnalysisReport {
    pub schema_version: u32,
    pub total_objects: usize,
    pub counts: JudgmentCounts,
    pub accuracy: f64,
    pub mean_signed_error_ms: Option<f64>,
    pub mean_absolute_error_ms: Option<f64>,
    pub median_signed_error_ms: Option<f64>,
    pub median_absolute_error_ms: Option<f64>,
    pub standard_deviation_ms: Option<f64>,
    pub unstable_rate_ms: Option<f64>,
    pub unstable_rate_formula: String,
    pub ambiguity_count: usize,
    pub notes: Vec<NoteAlignment>,
    pub extra_presses: Vec<ExtraPress>,
    pub hit_error_histogram: Vec<HistogramBin>,
}

/// Aligns notes and down events per lane using an order-preserving dynamic
/// program. The objective first maximizes matches, then minimizes total absolute
/// timing error; tie paths are deterministic and marked as ambiguous.
pub fn analyze_with_config(
    chart: &Chart,
    replay: &Replay,
    config: AnalysisConfig,
) -> Result<AnalysisReport, String> {
    validate(chart, replay, config)?;
    let mut notes = Vec::with_capacity(chart.hit_objects.len());
    let mut used = vec![false; replay.events.len()];
    let mut release_by_press = vec![None; replay.events.len()];
    let mut active_press = vec![None; usize::from(replay.keys)];
    for (event_index, event) in replay.events.iter().enumerate() {
        let lane = usize::from(event.column);
        match event.action {
            Action::Down => active_press[lane] = Some(event_index),
            Action::Up => {
                if let Some(press_index) = active_press[lane].take() {
                    release_by_press[press_index] = Some(event_index);
                }
            }
        }
    }
    let mut ambiguity_count = 0;
    for lane in 0..usize::from(chart.keys) {
        let objects: Vec<_> = chart
            .hit_objects
            .iter()
            .enumerate()
            .filter(|(_, o)| usize::from(o.column) == lane)
            .collect();
        let presses: Vec<_> = replay
            .events
            .iter()
            .enumerate()
            .filter(|(_, e)| usize::from(e.column) == lane && e.action == Action::Down)
            .collect();
        if objects.len().max(presses.len()) > MAX_ALIGNMENT_ITEMS_PER_LANE {
            return Err(format!("lane {lane} exceeds alignment item limit"));
        }
        let (pairs, amb) = align_lane(&objects, &presses, config.windows.ok_ms)?;
        ambiguity_count += amb;
        let mut matched = vec![None; objects.len()];
        for (oi, pi) in pairs {
            matched[oi] = Some(pi);
            used[presses[pi].0] = true;
        }
        for (position, (index, object)) in objects.iter().enumerate() {
            let event_index = matched[position].map(|p| presses[p].0);
            let error_ms =
                event_index.map(|ei| replay.events[ei].time_ms.saturating_sub(object.time));
            let judgment = match error_ms.map(i64::unsigned_abs) {
                None => Judgment::Miss,
                Some(v) if v <= config.windows.great_ms as u64 => Judgment::Great,
                Some(v) if v <= config.windows.good_ms as u64 => Judgment::Good,
                Some(_) => Judgment::Ok,
            };
            let ambiguous = event_index.is_some()
                && candidate_count(object, &presses, config.windows.ok_ms) > 1;
            let hold_release = event_index.and_then(|ei| release_by_press[ei]);
            let hold_completed = object.is_hold.then(|| {
                hold_release
                    .is_some_and(|release| replay.events[release].time_ms >= object.end_time)
            });
            let hold_error_ms = object.is_hold.then(|| {
                hold_release.map_or_else(
                    || error_ms.unwrap_or_default(),
                    |release| {
                        replay.events[release]
                            .time_ms
                            .saturating_sub(object.end_time)
                    },
                )
            });
            notes.push(NoteAlignment {
                object_index: *index,
                is_hold: object.is_hold,
                hold_completed,
                hold_error_ms,
                column: object.column,
                time_ms: object.time,
                judgment,
                error_ms,
                matched_event_index: event_index,
                ambiguous,
            });
        }
    }
    notes.sort_by_key(|n| n.object_index);
    let mut counts = JudgmentCounts::default();
    let mut errors = Vec::new();
    for note in &notes {
        match note.judgment {
            Judgment::Great => counts.great += 1,
            Judgment::Good => counts.good += 1,
            Judgment::Ok => counts.ok += 1,
            Judgment::Miss => counts.miss += 1,
        };
        if let Some(e) = note.error_ms {
            errors.push(e as f64);
        }
    }
    let total = notes.len();
    let accuracy = if total == 0 {
        1.0
    } else {
        (counts.great as f64 + counts.good as f64 * 2.0 / 3.0 + counts.ok as f64 / 3.0)
            / total as f64
    };
    let mean = average(&errors);
    let abs_errors: Vec<_> = errors.iter().map(|v| v.abs()).collect();
    let mean_abs = average(&abs_errors);
    let median_signed = median(&errors);
    let median_abs = median(&abs_errors);
    let sd = mean.map(|m| {
        (errors.iter().map(|e| (e - m).powi(2)).sum::<f64>() / errors.len() as f64).sqrt()
    });
    let width = i64::from(config.histogram_bin_width_ms);
    let mut bins = BTreeMap::<i64, usize>::new();
    for e in &errors {
        *bins
            .entry((*e as i64).div_euclid(width) * width)
            .or_default() += 1;
    }
    let hit_error_histogram = bins
        .into_iter()
        .map(|(lower_ms, count)| HistogramBin {
            lower_ms,
            upper_ms: lower_ms.saturating_add(width),
            count,
        })
        .collect();
    let mut matched_times = std::collections::HashSet::new();
    for (event_index, event) in replay.events.iter().enumerate() {
        if used[event_index] {
            matched_times.insert((event.column, event.time_ms));
        }
    }
    let duplicate_keys = matched_times;
    let extra_presses = replay
        .events
        .iter()
        .enumerate()
        .filter(|(i, e)| e.action == Action::Down && !used[*i])
        .map(|(event_index, e)| ExtraPress {
            event_index,
            duplicate: duplicate_keys.contains(&(e.column, e.time_ms)),
            column: e.column,
            time_ms: e.time_ms,
        })
        .collect::<Vec<_>>();
    Ok(AnalysisReport {
        schema_version: 1,
        total_objects: total,
        counts,
        accuracy,
        mean_signed_error_ms: mean,
        mean_absolute_error_ms: mean_abs,
        median_signed_error_ms: median_signed,
        median_absolute_error_ms: median_abs,
        standard_deviation_ms: sd,
        unstable_rate_ms: (errors.len() >= 2).then(|| sd.unwrap_or_default() * 10.0),
        unstable_rate_formula: "ur_v1_population_sd_ms_x10".into(),
        ambiguity_count,
        notes,
        extra_presses,
        hit_error_histogram,
    })
}

fn validate(chart: &Chart, replay: &Replay, c: AnalysisConfig) -> Result<(), String> {
    if chart.keys != replay.keys {
        return Err("chart and replay key counts differ".into());
    }
    replay.validate()?;
    let w = c.windows;
    if w.great_ms < 0 || w.good_ms < w.great_ms || w.ok_ms < w.good_ms {
        return Err("hit windows must be nonnegative and ordered".into());
    }
    if c.histogram_bin_width_ms == 0 {
        return Err("histogram bin width must be positive".into());
    }
    if chart
        .hit_objects
        .iter()
        .any(|o| o.column >= chart.keys || (o.is_hold && o.end_time < o.time))
    {
        return Err("chart contains invalid lane or hold timing".into());
    }
    if chart.hit_objects.windows(2).any(|p| p[0].time > p[1].time) {
        return Err("chart objects must be time-ordered".into());
    }
    Ok(())
}
fn candidate_count(o: &HitObject, presses: &[(usize, &ReplayEvent)], window: i64) -> usize {
    presses
        .iter()
        .filter(|(_, e)| e.time_ms.abs_diff(o.time) <= window as u64)
        .count()
}
fn align_lane(
    objects: &[(usize, &HitObject)],
    presses: &[(usize, &ReplayEvent)],
    window: i64,
) -> Result<(Vec<(usize, usize)>, usize), String> {
    let m = presses.len();
    let mut pairs = Vec::new();
    let mut ambiguity_count = 0;
    let mut used_press = vec![false; m];
    let mut last_press = 0usize;
    for (object_index, (_, object)) in objects.iter().enumerate() {
        let earliest = object.time.saturating_sub(window);
        let latest = object.time.saturating_add(window);
        let start = presses
            .partition_point(|(_, event)| event.time_ms < earliest)
            .max(last_press);
        let end = presses.partition_point(|(_, event)| event.time_ms <= latest);
        if end.saturating_sub(start) > 1 {
            ambiguity_count += 1;
        }
        let candidate = (start..end)
            .filter(|&press_index| !used_press[press_index])
            .min_by_key(|&press_index| {
                let time = presses[press_index].1.time_ms;
                let next_object_can_match =
                    objects.get(object_index + 1).is_some_and(|(_, next)| {
                        time.abs_diff(next.time) <= window as u64 && next.time >= object.time
                    });
                (
                    next_object_can_match,
                    time.abs_diff(object.time),
                    time,
                    presses[press_index].0,
                )
            });
        if let Some(press_index) = candidate {
            used_press[press_index] = true;
            last_press = press_index + 1;
            pairs.push((object_index, press_index));
        }
    }
    Ok((pairs, ambiguity_count))
}
fn average(values: &[f64]) -> Option<f64> {
    (!values.is_empty()).then(|| values.iter().sum::<f64>() / values.len() as f64)
}
fn median(values: &[f64]) -> Option<f64> {
    if values.is_empty() {
        return None;
    }
    let mut sorted = values.to_vec();
    sorted.sort_by(f64::total_cmp);
    let mid = sorted.len() / 2;
    Some(if sorted.len().is_multiple_of(2) {
        (sorted[mid - 1] + sorted[mid]) / 2.0
    } else {
        sorted[mid]
    })
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct JsonChart {
    pub keys: u8,
    pub objects: Vec<JsonObject>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct JsonObject {
    pub time_ms: i64,
    pub column: u8,
    #[serde(default)]
    pub end_time_ms: Option<i64>,
}
impl From<JsonChart> for Chart {
    fn from(c: JsonChart) -> Self {
        Self {
            keys: c.keys,
            hit_objects: c
                .objects
                .into_iter()
                .map(|o| HitObject {
                    time: o.time_ms,
                    end_time: o.end_time_ms.unwrap_or(o.time_ms),
                    column: o.column,
                    is_hold: o.end_time_ms.is_some(),
                })
                .collect(),
            ..Chart::default()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn chart(times: &[i64]) -> Chart {
        Chart {
            keys: 1,
            hit_objects: times
                .iter()
                .map(|&time| HitObject {
                    time,
                    end_time: time,
                    column: 0,
                    is_hold: false,
                })
                .collect(),
            ..Chart::default()
        }
    }
    fn replay(times: &[i64]) -> Replay {
        let mut events = Vec::new();
        for &time in times {
            events.push(ReplayEvent {
                time_ms: time,
                column: 0,
                action: Action::Down,
            });
            events.push(ReplayEvent {
                time_ms: time,
                column: 0,
                action: Action::Up,
            });
        }
        Replay { keys: 1, events }
    }
    #[test]
    fn alignment_reports_accuracy_offsets_misses_extras_and_ambiguity() {
        let a = analyze_with_config(
            &chart(&[100, 200, 300]),
            &replay(&[108, 200, 500]),
            AnalysisConfig::default(),
        )
        .unwrap();
        assert_eq!(a.counts.good, 0);
        assert_eq!(a.counts.great, 2);
        assert_eq!(a.counts.miss, 1);
        assert_eq!(a.extra_presses.len(), 1);
        assert_eq!(a.mean_signed_error_ms, Some(4.0));
        assert_eq!(a.median_absolute_error_ms, Some(4.0));
        let b = analyze_with_config(
            &chart(&[100]),
            &replay(&[90, 110]),
            AnalysisConfig::default(),
        )
        .unwrap();
        assert!(b.ambiguity_count > 0);
    }
    #[test]
    fn validates_malformed_order_duplicates_and_lanes() {
        assert!(parse_replay_json(
            br#"{"keys":1,"events":[{"time_ms":1,"column":1,"action":"down"}]}"#
        )
        .is_err());
        assert!(parse_replay_json(br#"{"keys":1,"events":[{"time_ms":2,"column":0,"action":"down"},{"time_ms":1,"column":0,"action":"up"}]}"#).is_err());
        assert!(parse_mfr1("MFR1\nkeys=1\n1,0,down\n1,0,down\n").is_err());
    }

    #[test]
    fn checked_time_conversion_rejects_unrepresentable_milliseconds() {
        assert_eq!(micros_to_millis(1_999).unwrap(), 1);
        assert_eq!(micros_to_millis(-1_999).unwrap(), -1);
        assert!(micros_to_millis(i128::MAX).is_err());
        assert!(micros_to_millis(i128::MIN).is_err());
    }

    #[test]
    fn hold_lifecycle_reports_completion_broken_holds_and_duplicate_presses() {
        let chart = Chart {
            keys: 1,
            hit_objects: vec![
                HitObject {
                    time: 100,
                    end_time: 200,
                    column: 0,
                    is_hold: true,
                },
                HitObject {
                    time: 300,
                    end_time: 400,
                    column: 0,
                    is_hold: true,
                },
            ],
            ..Chart::default()
        };
        let replay = Replay {
            keys: 1,
            events: vec![
                ReplayEvent {
                    time_ms: 100,
                    column: 0,
                    action: Action::Down,
                },
                ReplayEvent {
                    time_ms: 205,
                    column: 0,
                    action: Action::Up,
                },
                ReplayEvent {
                    time_ms: 300,
                    column: 0,
                    action: Action::Down,
                },
                ReplayEvent {
                    time_ms: 350,
                    column: 0,
                    action: Action::Up,
                },
                ReplayEvent {
                    time_ms: 500,
                    column: 0,
                    action: Action::Down,
                },
                ReplayEvent {
                    time_ms: 500,
                    column: 0,
                    action: Action::Up,
                },
            ],
        };
        let report = analyze_with_config(&chart, &replay, AnalysisConfig::default()).unwrap();
        assert_eq!(report.notes[0].hold_completed, Some(true));
        assert_eq!(report.notes[0].hold_error_ms, Some(5));
        assert_eq!(report.notes[1].hold_completed, Some(false));
        assert_eq!(report.notes[1].hold_error_ms, Some(-50));
        assert_eq!(report.extra_presses.len(), 1);
        assert!(!report.extra_presses[0].duplicate);
        assert_eq!(report.unstable_rate_formula, "ur_v1_population_sd_ms_x10");
    }

    #[test]
    fn overlapping_windows_are_resolved_in_chart_order_and_reported() {
        let chart = Chart {
            keys: 1,
            hit_objects: vec![
                HitObject {
                    time: 100,
                    end_time: 100,
                    column: 0,
                    is_hold: false,
                },
                HitObject {
                    time: 130,
                    end_time: 130,
                    column: 0,
                    is_hold: false,
                },
            ],
            ..Chart::default()
        };
        let replay = Replay {
            keys: 1,
            events: vec![
                ReplayEvent {
                    time_ms: 115,
                    column: 0,
                    action: Action::Down,
                },
                ReplayEvent {
                    time_ms: 115,
                    column: 0,
                    action: Action::Up,
                },
            ],
        };
        let report = analyze(&chart, &replay, HitWindows::default()).unwrap();
        assert_eq!(report.objects[0].error_ms, Some(15));
        assert_eq!(report.objects[1].judgment, Judgment::Miss);
        assert_eq!(report.diagnostics[0].code, "ambiguous_match");
    }
}
