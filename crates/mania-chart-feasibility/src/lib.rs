use serde::{Deserialize, Serialize};

pub const MAX_LANES: u8 = 32;
pub const MAX_EVENTS: usize = 1_000_000;
pub const MAX_DENSITY_WINDOW_MS: u32 = 60_000;

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq)]
pub struct ChartEvent {
    pub time_ms: f64,
    pub lane: u8,
    #[serde(default)]
    pub end_time_ms: Option<f64>,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
pub struct ChartInput {
    pub lane_count: u8,
    pub events: Vec<ChartEvent>,
    #[serde(default)]
    pub timing_points_ms: Vec<f64>,
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq)]
pub struct ConstraintProfile {
    pub max_lanes: u8,
    pub max_simultaneous_events: u8,
    pub max_events_per_window: u16,
    pub density_window_ms: u32,
    pub max_hold_overlap_per_lane: u8,
    pub timing_tolerance_ms: f64,
}

impl Default for ConstraintProfile {
    fn default() -> Self {
        Self {
            max_lanes: 8,
            max_simultaneous_events: 8,
            max_events_per_window: 24,
            density_window_ms: 1_000,
            max_hold_overlap_per_lane: 1,
            timing_tolerance_ms: 1.0,
        }
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "snake_case")]
pub enum Severity {
    Warning,
    Error,
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "snake_case")]
pub enum FindingCode {
    InvalidLaneCount,
    InvalidLane,
    InvalidTiming,
    InvalidDuration,
    LaneOccupancy,
    SimultaneousEvents,
    HoldOverlap,
    EventDensity,
    TimingInconsistency,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
pub struct Finding {
    pub code: FindingCode,
    pub severity: Severity,
    pub event_start: usize,
    pub event_end: usize,
    pub start_ms: Option<f64>,
    pub end_ms: Option<f64>,
    pub measured: f64,
    pub threshold: f64,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
pub struct Summary {
    pub event_count: usize,
    pub lane_count: u8,
    pub duration_ms: f64,
    pub peak_simultaneous_events: usize,
    pub peak_events_per_window: usize,
    pub peak_hold_overlap_per_lane: usize,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
pub struct AnalysisReport {
    pub valid: bool,
    pub summary: Summary,
    pub findings: Vec<Finding>,
}

pub fn analyze(chart: &ChartInput, profile: &ConstraintProfile) -> Result<AnalysisReport, String> {
    validate_profile(profile)?;
    if chart.events.len() > MAX_EVENTS {
        return Err(format!("event count exceeds {MAX_EVENTS}"));
    }
    let mut findings = Vec::new();
    if chart.lane_count == 0 || chart.lane_count > profile.max_lanes {
        findings.push(finding(
            FindingCode::InvalidLaneCount,
            Severity::Error,
            0,
            0,
            None,
            None,
            f64::from(chart.lane_count),
            f64::from(profile.max_lanes),
        ));
    }
    let mut order: Vec<usize> = (0..chart.events.len()).collect();
    order.sort_by(|&a, &b| {
        chart.events[a]
            .time_ms
            .total_cmp(&chart.events[b].time_ms)
            .then(a.cmp(&b))
    });
    let mut valid_events = Vec::new();
    let mut max_end: f64 = 0.0;
    for &index in &order {
        let event = chart.events[index];
        if !event.time_ms.is_finite() {
            findings.push(finding(
                FindingCode::InvalidTiming,
                Severity::Error,
                index,
                index,
                None,
                None,
                event.time_ms,
                0.0,
            ));
            continue;
        }
        if event.lane == 0 || event.lane > chart.lane_count || event.lane > MAX_LANES {
            findings.push(finding(
                FindingCode::InvalidLane,
                Severity::Error,
                index,
                index,
                Some(event.time_ms),
                event.end_time_ms,
                f64::from(event.lane),
                f64::from(chart.lane_count),
            ));
        }
        if let Some(end) = event.end_time_ms {
            if !end.is_finite() || end < event.time_ms {
                findings.push(finding(
                    FindingCode::InvalidDuration,
                    Severity::Error,
                    index,
                    index,
                    Some(event.time_ms),
                    Some(end),
                    end,
                    event.time_ms,
                ));
                continue;
            }
            max_end = max_end.max(end);
        }
        max_end = max_end.max(event.time_ms);
        valid_events.push((index, event));
    }

    let mut peak_simultaneous = 0;
    let mut simultaneous_ranges = Vec::new();
    let mut cursor = 0;
    while cursor < valid_events.len() {
        let start = cursor;
        let time = valid_events[cursor].1.time_ms;
        while cursor < valid_events.len() && valid_events[cursor].1.time_ms == time {
            cursor += 1;
        }
        let count = cursor - start;
        peak_simultaneous = peak_simultaneous.max(count);
        if count > usize::from(profile.max_simultaneous_events) {
            simultaneous_ranges.push((
                valid_events[start].0,
                valid_events[cursor - 1].0,
                time,
                count,
            ));
        }
    }
    for (a, b, time, count) in simultaneous_ranges {
        findings.push(finding(
            FindingCode::SimultaneousEvents,
            Severity::Error,
            a.min(b),
            a.max(b),
            Some(time),
            Some(time),
            count as f64,
            f64::from(profile.max_simultaneous_events),
        ));
    }

    let mut lane_events: Vec<_> = valid_events
        .iter()
        .map(|(index, event)| (event.lane, event.time_ms, *index))
        .collect();
    lane_events.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.total_cmp(&b.1)).then(a.2.cmp(&b.2)));
    let mut lane_cursor = 0;
    while lane_cursor < lane_events.len() {
        let mut lane_end = lane_cursor + 1;
        while lane_end < lane_events.len()
            && lane_events[lane_end].0 == lane_events[lane_cursor].0
            && lane_events[lane_end].1 == lane_events[lane_cursor].1
        {
            lane_end += 1;
        }
        if lane_end - lane_cursor > 1 {
            let first = lane_events[lane_cursor].2;
            let last = lane_events[lane_end - 1].2;
            findings.push(finding(
                FindingCode::LaneOccupancy,
                Severity::Error,
                first.min(last),
                first.max(last),
                Some(lane_events[lane_cursor].1),
                Some(lane_events[lane_cursor].1),
                (lane_end - lane_cursor) as f64,
                1.0,
            ));
        }
        lane_cursor = lane_end;
    }

    let mut peak_density = 0;
    let mut left = 0;
    let mut density_ranges = Vec::new();
    for right in 0..valid_events.len() {
        while valid_events[right].1.time_ms - valid_events[left].1.time_ms
            > f64::from(profile.density_window_ms)
        {
            left += 1;
        }
        let count = right - left + 1;
        peak_density = peak_density.max(count);
        if count > usize::from(profile.max_events_per_window)
            && (right == valid_events.len() - 1
                || valid_events[right + 1].1.time_ms - valid_events[left].1.time_ms
                    > f64::from(profile.density_window_ms))
        {
            density_ranges.push((
                valid_events[left].0,
                valid_events[right].0,
                valid_events[left].1.time_ms,
                valid_events[right].1.time_ms,
                count,
            ));
        }
    }
    for (a, b, start, end, count) in density_ranges {
        findings.push(finding(
            FindingCode::EventDensity,
            Severity::Error,
            a.min(b),
            a.max(b),
            Some(start),
            Some(end),
            count as f64,
            f64::from(profile.max_events_per_window),
        ));
    }

    let mut holds = Vec::new();
    for &(index, event) in &valid_events {
        if let Some(end) = event.end_time_ms {
            if end > event.time_ms {
                holds.push((event.lane, event.time_ms, end, index));
            }
        }
    }
    holds.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.total_cmp(&b.1)).then(a.3.cmp(&b.3)));
    let mut peak_hold_overlap = 0;
    let mut group_start = 0;
    while group_start < holds.len() {
        let lane = holds[group_start].0;
        let mut active: Vec<(f64, usize)> = Vec::new();
        let mut group_end = group_start;
        while group_end < holds.len() && holds[group_end].0 == lane {
            let (hold_lane, start, end, event_index) = holds[group_end];
            active.retain(|(active_end, _)| *active_end > start);
            active.push((end, event_index));
            peak_hold_overlap = peak_hold_overlap.max(active.len());
            if active.len() > usize::from(profile.max_hold_overlap_per_lane) {
                let first = active.iter().map(|(_, i)| *i).min().unwrap_or(event_index);
                let last = active.iter().map(|(_, i)| *i).max().unwrap_or(event_index);
                findings.push(finding(
                    FindingCode::HoldOverlap,
                    Severity::Error,
                    first,
                    last,
                    Some(start),
                    Some(end),
                    active.len() as f64,
                    f64::from(profile.max_hold_overlap_per_lane),
                ));
            }
            let _ = hold_lane;
            group_end += 1;
        }
        group_start = group_end;
    }

    let mut previous = None;
    for (index, &time) in chart.timing_points_ms.iter().enumerate() {
        if !time.is_finite() {
            findings.push(finding(
                FindingCode::InvalidTiming,
                Severity::Error,
                index,
                index,
                None,
                None,
                time,
                0.0,
            ));
            continue;
        }
        if let Some(prior) = previous {
            let delta: f64 = time - prior;
            if delta < -profile.timing_tolerance_ms {
                findings.push(finding(
                    FindingCode::TimingInconsistency,
                    Severity::Warning,
                    index - 1,
                    index,
                    Some(prior),
                    Some(time),
                    delta.abs(),
                    profile.timing_tolerance_ms,
                ));
            }
        }
        previous = Some(time);
    }
    findings.sort_by(|a, b| {
        a.code
            .cmp(&b.code)
            .then(a.event_start.cmp(&b.event_start))
            .then(a.event_end.cmp(&b.event_end))
            .then(
                a.start_ms
                    .unwrap_or(f64::NEG_INFINITY)
                    .total_cmp(&b.start_ms.unwrap_or(f64::NEG_INFINITY)),
            )
    });
    let valid = findings.iter().all(|item| item.severity != Severity::Error);
    Ok(AnalysisReport {
        valid,
        summary: Summary {
            event_count: chart.events.len(),
            lane_count: chart.lane_count,
            duration_ms: max_end,
            peak_simultaneous_events: peak_simultaneous,
            peak_events_per_window: peak_density,
            peak_hold_overlap_per_lane: peak_hold_overlap,
        },
        findings,
    })
}

fn validate_profile(profile: &ConstraintProfile) -> Result<(), String> {
    if profile.max_lanes == 0 || profile.max_lanes > MAX_LANES {
        return Err(format!("max_lanes must be in 1..={MAX_LANES}"));
    }
    if profile.max_simultaneous_events == 0 {
        return Err("max_simultaneous_events must be positive".into());
    }
    if profile.max_events_per_window == 0 {
        return Err("max_events_per_window must be positive".into());
    }
    if profile.density_window_ms == 0 || profile.density_window_ms > MAX_DENSITY_WINDOW_MS {
        return Err(format!(
            "density_window_ms must be in 1..={MAX_DENSITY_WINDOW_MS}"
        ));
    }
    if profile.max_hold_overlap_per_lane == 0 {
        return Err("max_hold_overlap_per_lane must be positive".into());
    }
    if !profile.timing_tolerance_ms.is_finite()
        || profile.timing_tolerance_ms < 0.0
        || profile.timing_tolerance_ms > 60_000.0
    {
        return Err("timing_tolerance_ms must be finite and in 0..=60000".into());
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn finding(
    code: FindingCode,
    severity: Severity,
    event_start: usize,
    event_end: usize,
    start_ms: Option<f64>,
    end_ms: Option<f64>,
    measured: f64,
    threshold: f64,
) -> Finding {
    Finding {
        code,
        severity,
        event_start,
        event_end,
        start_ms,
        end_ms,
        measured,
        threshold,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn boundary_and_overlap_rules_are_deterministic() {
        let chart = ChartInput {
            lane_count: 4,
            events: vec![
                ChartEvent {
                    time_ms: 0.0,
                    lane: 1,
                    end_time_ms: Some(100.0),
                },
                ChartEvent {
                    time_ms: 100.0,
                    lane: 1,
                    end_time_ms: None,
                },
                ChartEvent {
                    time_ms: 50.0,
                    lane: 2,
                    end_time_ms: Some(150.0),
                },
            ],
            timing_points_ms: vec![0.0, 1.0, -0.01],
        };
        let report = analyze(&chart, &ConstraintProfile::default()).unwrap();
        assert_eq!(report.summary.peak_hold_overlap_per_lane, 1);
        assert!(report
            .findings
            .iter()
            .any(|item| item.code == FindingCode::TimingInconsistency));
        assert_eq!(
            report,
            analyze(&chart, &ConstraintProfile::default()).unwrap()
        );
    }

    #[test]
    fn overlapping_holds_and_exact_density_boundary_are_reported() {
        let chart = ChartInput {
            lane_count: 2,
            events: vec![
                ChartEvent {
                    time_ms: 0.0,
                    lane: 1,
                    end_time_ms: Some(200.0),
                },
                ChartEvent {
                    time_ms: 100.0,
                    lane: 1,
                    end_time_ms: Some(250.0),
                },
                ChartEvent {
                    time_ms: 1_001.0,
                    lane: 2,
                    end_time_ms: None,
                },
            ],
            timing_points_ms: vec![],
        };
        let profile = ConstraintProfile {
            max_events_per_window: 2,
            ..ConstraintProfile::default()
        };
        let report = analyze(&chart, &profile).unwrap();
        assert!(report
            .findings
            .iter()
            .any(|item| item.code == FindingCode::HoldOverlap));
        assert!(!report
            .findings
            .iter()
            .any(|item| item.code == FindingCode::EventDensity));
    }
}
