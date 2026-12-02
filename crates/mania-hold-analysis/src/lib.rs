//! Deterministic hold and roll geometry analysis for osu!mania charts.

use mania_parser::{Chart, HitObject};
use serde::{Deserialize, Serialize};
use std::fmt;

pub const MAX_HIT_OBJECTS: usize = 1_000_000;
pub const MAX_LANES: u8 = 18;
pub const MAX_TIMING_TOLERANCE_MS: u32 = 10_000;

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum IntervalKind {
    Hold,
    Roll,
}

/// Half-open chart-time interval. A release at `end_ms` frees the lane at that instant.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct HoldInterval {
    pub lane: u8,
    pub start_ms: i64,
    pub end_ms: i64,
    pub kind: IntervalKind,
    pub source_event: usize,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AnalysisConfig {
    /// Events within this many milliseconds are reported as timing-window edge cases.
    pub timing_tolerance_ms: u32,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
pub struct Diagnostic {
    pub code: &'static str,
    pub source_event: Option<usize>,
    pub message: String,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AnalysisError(pub Vec<Diagnostic>);

impl fmt::Display for AnalysisError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        for (index, diagnostic) in self.0.iter().enumerate() {
            if index > 0 {
                writeln!(formatter)?;
            }
            write!(formatter, "{}: {}", diagnostic.code, diagnostic.message)?;
        }
        Ok(())
    }
}

impl std::error::Error for AnalysisError {}

#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
pub struct GeometryEvent {
    pub kind: &'static str,
    pub lane: u8,
    pub time_ms: i64,
    pub source_event: usize,
    pub related_event: Option<usize>,
    pub explanation: String,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
pub struct LaneSummary {
    pub lane: u8,
    pub interval_count: usize,
    pub occupancy_ms: i128,
    pub longest_occupancy_ms: i64,
    pub release_gap_count: usize,
    pub minimum_release_gap_ms: Option<i64>,
    pub transition_count: usize,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
pub struct Analysis {
    pub schema_version: u8,
    pub timing_tolerance_ms: u32,
    pub intervals: Vec<HoldInterval>,
    pub events: Vec<GeometryEvent>,
    pub lanes: Vec<LaneSummary>,
    pub diagnostics: Vec<Diagnostic>,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct HoldChartInput {
    pub chart: Chart,
    pub config: AnalysisConfig,
    /// Optional aligned per-object kinds. `roll` identifies a roll interval.
    pub interval_kinds: Vec<IntervalKind>,
}

impl Analysis {
    pub fn build(chart: &Chart) -> Result<Self, AnalysisError> {
        Self::build_with_config(chart, AnalysisConfig::default(), &[])
    }

    pub fn build_with_config(
        chart: &Chart,
        config: AnalysisConfig,
        kinds: &[IntervalKind],
    ) -> Result<Self, AnalysisError> {
        let mut errors = Vec::new();
        if chart.hit_objects.len() > MAX_HIT_OBJECTS {
            return Err(AnalysisError(vec![diagnostic(
                "resource_limit",
                None,
                "Chart exceeds the hit-object limit",
            )]));
        }
        if chart.keys == 0 || chart.keys > MAX_LANES {
            errors.push(diagnostic(
                "invalid_lane_count",
                None,
                "Lane count must be between 1 and 18",
            ));
        }
        if config.timing_tolerance_ms > MAX_TIMING_TOLERANCE_MS {
            errors.push(diagnostic(
                "invalid_tolerance",
                None,
                "Timing tolerance may not exceed 10000 ms",
            ));
        }
        if !kinds.is_empty() && kinds.len() != chart.hit_objects.len() {
            errors.push(diagnostic(
                "invalid_kind_count",
                None,
                "interval_kinds must be empty or match the hit-object count",
            ));
        }
        let mut intervals = Vec::with_capacity(chart.hit_objects.len());
        for (index, object) in chart.hit_objects.iter().enumerate() {
            if let Some(interval) = make_interval(
                object,
                index,
                chart.keys,
                kinds.get(index).copied(),
                &mut errors,
            ) {
                intervals.push(interval);
            }
        }
        if !errors.is_empty() {
            return Err(AnalysisError(errors));
        }
        intervals.sort_by_key(|item| (item.start_ms, item.lane, item.end_ms, item.source_event));
        let tolerance = i64::from(config.timing_tolerance_ms);
        let mut events = Vec::new();
        let mut lane_rows = Vec::with_capacity(usize::from(chart.keys));
        for lane in 0..chart.keys {
            let lane_intervals: Vec<_> =
                intervals.iter().filter(|item| item.lane == lane).collect();
            let mut occupancy = 0i128;
            let mut longest = 0i64;
            let mut gap_count = 0;
            let mut min_gap: Option<i64> = None;
            let mut transitions = 0;
            let mut prior_intervals: Vec<&HoldInterval> = Vec::new();
            for (position, interval) in lane_intervals.iter().enumerate() {
                let duration = interval.end_ms - interval.start_ms;
                occupancy += i128::from(duration);
                longest = longest.max(duration);
                events.push(GeometryEvent {
                    kind: if interval.kind == IntervalKind::Hold {
                        "press"
                    } else {
                        "roll_start"
                    },
                    lane,
                    time_ms: interval.start_ms,
                    source_event: interval.source_event,
                    related_event: None,
                    explanation: format!("{} begins in lane {lane}", kind_name(interval.kind)),
                });
                events.push(GeometryEvent {
                    kind: "release",
                    lane,
                    time_ms: interval.end_ms,
                    source_event: interval.source_event,
                    related_event: None,
                    explanation: format!("{} releases lane {lane}", kind_name(interval.kind)),
                });
                if let Some(previous) = prior_intervals
                    .iter()
                    .copied()
                    .filter(|previous| previous.end_ms <= interval.start_ms)
                    .max_by_key(|previous| (previous.end_ms, previous.source_event))
                {
                    let gap = interval.start_ms - previous.end_ms;
                    if gap >= 0 {
                        gap_count += 1;
                        min_gap = Some(min_gap.map_or(gap, |value| value.min(gap)));
                    }
                    if gap >= 0 {
                        transitions += 1;
                    }
                    if gap == 0 {
                        events.push(GeometryEvent {
                            kind: "transition",
                            lane,
                            time_ms: interval.start_ms,
                            source_event: interval.source_event,
                            related_event: Some(previous.source_event),
                            explanation: format!(
                                "lane {lane} is re-pressed at the previous release"
                            ),
                        });
                    } else if gap > 0 {
                        events.push(GeometryEvent {
                            kind: "release_gap",
                            lane,
                            time_ms: previous.end_ms,
                            source_event: previous.source_event,
                            related_event: Some(interval.source_event),
                            explanation: format!(
                                "lane {lane} is free for {gap} ms before the next press"
                            ),
                        });
                    }
                    if gap.abs() <= tolerance {
                        events.push(GeometryEvent {
                            kind: "timing_edge",
                            lane,
                            time_ms: interval.start_ms,
                            source_event: interval.source_event,
                            related_event: Some(previous.source_event),
                            explanation: format!("press and release are within {tolerance} ms"),
                        });
                    }
                }
                for other in lane_intervals.iter().take(position).rev() {
                    if other.end_ms <= interval.start_ms {
                        break;
                    }
                    let overlap =
                        other.end_ms.min(interval.end_ms) - interval.start_ms.max(other.start_ms);
                    if overlap > 0 {
                        events.push(GeometryEvent {
                            kind: "lane_conflict",
                            lane,
                            time_ms: interval.start_ms.max(other.start_ms),
                            source_event: interval.source_event,
                            related_event: Some(other.source_event),
                            explanation: format!(
                                "lane {lane} has overlapping intervals for {overlap} ms"
                            ),
                        });
                    }
                }
                prior_intervals.push(interval);
            }
            lane_rows.push(LaneSummary {
                lane,
                interval_count: lane_intervals.len(),
                occupancy_ms: occupancy,
                longest_occupancy_ms: longest,
                release_gap_count: gap_count,
                minimum_release_gap_ms: min_gap,
                transition_count: transitions,
            });
        }
        // Cross-lane overlap sweep, maintaining only intervals whose ends exceed the next start.
        let mut active: Vec<&HoldInterval> = Vec::new();
        for interval in &intervals {
            active.retain(|previous| previous.end_ms > interval.start_ms);
            for previous in &active {
                let overlap =
                    previous.end_ms.min(interval.end_ms) - interval.start_ms.max(previous.start_ms);
                if overlap > 0 {
                    events.push(GeometryEvent {
                        kind: "overlap",
                        lane: interval.lane,
                        time_ms: interval.start_ms.max(previous.start_ms),
                        source_event: interval.source_event,
                        related_event: Some(previous.source_event),
                        explanation: format!(
                            "lanes {} and {} overlap for {overlap} ms",
                            previous.lane, interval.lane
                        ),
                    });
                }
            }
            active.push(interval);
        }
        events.sort_by_key(|event| {
            (
                event.time_ms,
                event.lane,
                event.kind,
                event.source_event,
                event.related_event,
            )
        });
        Ok(Self {
            schema_version: 1,
            timing_tolerance_ms: config.timing_tolerance_ms,
            intervals,
            events,
            lanes: lane_rows,
            diagnostics: Vec::new(),
        })
    }
}

fn make_interval(
    object: &HitObject,
    index: usize,
    lane_count: u8,
    kind: Option<IntervalKind>,
    errors: &mut Vec<Diagnostic>,
) -> Option<HoldInterval> {
    if object.column >= lane_count {
        errors.push(diagnostic(
            "invalid_lane",
            Some(index),
            format!(
                "Object lane {} is outside chart lane count {lane_count}",
                object.column
            ),
        ));
        return None;
    }
    if object.time < 0 || object.end_time < object.time {
        errors.push(diagnostic(
            "invalid_interval",
            Some(index),
            format!(
                "Object interval {}..{} must have nonnegative start and end no earlier than start",
                object.time, object.end_time
            ),
        ));
        return None;
    }
    let kind = kind.unwrap_or(IntervalKind::Hold);
    if object.end_time == object.time {
        if object.is_hold || kind == IntervalKind::Roll {
            errors.push(diagnostic(
                "zero_duration_interval",
                Some(index),
                "Hold or roll interval must have positive duration",
            ));
            return None;
        }
        return None;
    }
    if !object.is_hold && kind == IntervalKind::Hold {
        errors.push(diagnostic(
            "kind_mismatch",
            Some(index),
            "A tap cannot be labeled as a hold interval",
        ));
        return None;
    }
    Some(HoldInterval {
        lane: object.column,
        start_ms: object.time,
        end_ms: object.end_time,
        kind,
        source_event: index,
    })
}

fn kind_name(kind: IntervalKind) -> &'static str {
    match kind {
        IntervalKind::Hold => "hold",
        IntervalKind::Roll => "roll",
    }
}
fn diagnostic(
    code: &'static str,
    source_event: Option<usize>,
    message: impl Into<String>,
) -> Diagnostic {
    Diagnostic {
        code,
        source_event,
        message: message.into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mania_parser::{Metadata, TimingPoint};

    fn chart(objects: Vec<HitObject>) -> Chart {
        Chart {
            keys: 2,
            hit_objects: objects,
            metadata: Metadata::default(),
            timing_points: Vec::<TimingPoint>::new(),
            ..Chart::default()
        }
    }

    #[test]
    fn reports_lane_conflict_overlap_and_release_transition_with_stable_provenance() {
        let chart = chart(vec![
            HitObject {
                time: 0,
                end_time: 100,
                column: 0,
                is_hold: true,
            },
            HitObject {
                time: 100,
                end_time: 200,
                column: 0,
                is_hold: true,
            },
            HitObject {
                time: 50,
                end_time: 150,
                column: 1,
                is_hold: true,
            },
            HitObject {
                time: 80,
                end_time: 120,
                column: 0,
                is_hold: true,
            },
        ]);
        let result = Analysis::build_with_config(
            &chart,
            AnalysisConfig {
                timing_tolerance_ms: 5,
            },
            &[],
        )
        .unwrap();
        assert!(result.events.iter().any(|event| event.kind == "transition"));
        assert!(result.events.iter().any(|event| event.kind == "overlap"));
        assert!(result
            .events
            .iter()
            .any(|event| event.kind == "lane_conflict"));
        assert_eq!(result.lanes[0].interval_count, 3);
    }

    #[test]
    fn malformed_interval_has_actionable_source_index() {
        let chart = chart(vec![HitObject {
            time: 10,
            end_time: 5,
            column: 0,
            is_hold: true,
        }]);
        let error = Analysis::build(&chart).unwrap_err();
        assert_eq!(error.0[0].source_event, Some(0));
        assert_eq!(error.0[0].code, "invalid_interval");
    }
}
