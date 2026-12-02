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
            if ambiguous {
                ambiguity_count += 1;
            }
            notes.push(NoteAlignment {
                object_index: *index,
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
    let extra_presses = replay
        .events
        .iter()
        .enumerate()
        .filter(|(i, e)| e.action == Action::Down && !used[*i])
        .map(|(event_index, e)| ExtraPress {
            event_index,
            column: e.column,
            time_ms: e.time_ms,
        })
        .collect();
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
    let (n, m) = (objects.len(), presses.len());
    let stride = m + 1;
    let mut score = vec![(0usize, 0u128); (n + 1) * (m + 1)];
    let mut ways = vec![0u8; (n + 1) * (m + 1)];
    let mut choice = vec![0u8; (n + 1) * (m + 1)];
    for i in 0..=n {
        ways[i * stride + m] = 1;
    }
    for j in 0..=m {
        ways[n * stride + j] = 1;
    }
    for i in (0..n).rev() {
        for j in (0..m).rev() {
            let at = i * stride + j;
            let mut best = score[(i + 1) * stride + j];
            let mut ch = 1;
            let skip_press = score[i * stride + j + 1];
            if skip_press.0 > best.0 || (skip_press.0 == best.0 && skip_press.1 < best.1) {
                best = skip_press;
                ch = 2;
            }
            let delta = presses[j]
                .1
                .time_ms
                .saturating_sub(objects[i].1.time)
                .unsigned_abs();
            if delta <= window as u64 {
                let child = score[(i + 1) * stride + j + 1];
                let hit = (child.0 + 1, child.1 + u128::from(delta));
                if hit.0 > best.0 || (hit.0 == best.0 && hit.1 < best.1) {
                    best = hit;
                    ch = 3;
                }
            }
            let mut count = 0u8;
            if score[(i + 1) * stride + j] == best {
                count = count.saturating_add(ways[(i + 1) * stride + j]);
            }
            if score[i * stride + j + 1] == best {
                count = count.saturating_add(ways[i * stride + j + 1]);
            }
            if delta <= window as u64
                && (
                    score[(i + 1) * stride + j + 1].0 + 1,
                    score[(i + 1) * stride + j + 1].1 + u128::from(delta),
                ) == best
            {
                count = count.saturating_add(ways[(i + 1) * stride + j + 1]);
            }
            score[at] = best;
            ways[at] = count.min(2);
            choice[at] = ch;
        }
    }
    let ambiguous = usize::from(ways[0] > 1);
    let (mut i, mut j) = (0, 0);
    let mut pairs = Vec::new();
    while i < n && j < m {
        let at = i * stride + j;
        if choice[at] == 3 {
            pairs.push((i, j));
            i += 1;
            j += 1;
        } else if choice[at] == 2 {
            j += 1;
        } else {
            i += 1;
        }
    }
    Ok((pairs, ambiguous))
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
