use mania_parser::Chart;
use serde::Serialize;

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Severity {
    Warning,
    Error,
}

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum FindingCode {
    InvalidLane,
    InvalidTiming,
    InvalidDuration,
    ConflictingInterval,
}

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum EventKind {
    HitObject,
    TimingPoint,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
pub struct EventRef {
    pub kind: EventKind,
    pub index: usize,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct TimingContext {
    pub start_ms: Option<f64>,
    pub end_ms: Option<f64>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Finding {
    pub code: FindingCode,
    pub severity: Severity,
    pub events: Vec<EventRef>,
    pub timing: TimingContext,
    pub message: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct ValidationConfig {
    pub invalid_lanes: bool,
    pub malformed_timing: bool,
    pub impossible_durations: bool,
    pub conflicting_intervals: bool,
    pub max_findings: usize,
}
impl Default for ValidationConfig {
    fn default() -> Self {
        Self {
            invalid_lanes: true,
            malformed_timing: true,
            impossible_durations: true,
            conflicting_intervals: true,
            max_findings: 10_000,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum RepairClass {
    SafeNormalization,
    AuthorReview,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct RepairSuggestion {
    pub event: EventRef,
    pub class: RepairClass,
    pub operation: String,
    pub rationale: String,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct ValidationReport {
    pub findings: Vec<Finding>,
    pub repairs: Vec<RepairSuggestion>,
    pub unresolved_conflicts: Vec<FindingCode>,
}

pub fn validate(chart: &Chart, config: &ValidationConfig) -> ValidationReport {
    let mut findings = Vec::new();
    for (index, point) in chart.timing_points.iter().enumerate() {
        if config.malformed_timing
            && (!point.time.is_finite()
                || !point.beat_length.is_finite()
                || point.beat_length == 0.0)
        {
            findings.push(finding(
                FindingCode::InvalidTiming,
                vec![event(EventKind::TimingPoint, index)],
                Some(point.time),
                Some(point.time),
                "Timing values must be finite and beat length nonzero",
            ));
        }
    }
    for (index, object) in chart.hit_objects.iter().enumerate() {
        if config.invalid_lanes && (chart.keys == 0 || object.column >= chart.keys) {
            findings.push(finding(
                FindingCode::InvalidLane,
                vec![event(EventKind::HitObject, index)],
                Some(object.time as f64),
                Some(object.end_time as f64),
                "Lane assignment is outside the chart key range",
            ));
        }
        if config.impossible_durations
            && (object.end_time < object.time
                || (object.is_hold && object.end_time == object.time)
                || (!object.is_hold && object.end_time != object.time))
        {
            findings.push(finding(
                FindingCode::InvalidDuration,
                vec![event(EventKind::HitObject, index)],
                Some(object.time as f64),
                Some(object.end_time as f64),
                "Object duration is inconsistent with its type",
            ));
        }
    }
    if config.conflicting_intervals {
        let mut objects: Vec<_> = chart.hit_objects.iter().enumerate().collect();
        objects
            .sort_by_key(|(index, object)| (object.column, object.time, object.end_time, *index));
        for left_position in 0..objects.len() {
            let (left_index, left) = objects[left_position];
            if !left.is_hold {
                continue;
            }
            for &(right_index, right) in &objects[left_position + 1..] {
                if right.column != left.column {
                    break;
                }
                if right.time >= left.end_time {
                    break;
                }
                findings.push(finding(
                    FindingCode::ConflictingInterval,
                    vec![
                        event(EventKind::HitObject, left_index),
                        event(EventKind::HitObject, right_index),
                    ],
                    Some(right.time as f64),
                    Some(left.end_time.min(right.end_time) as f64),
                    "Objects overlap in the same lane",
                ));
            }
        }
    }
    findings.sort_by_key(finding_key);
    findings.truncate(config.max_findings);
    let repairs = findings
        .iter()
        .filter(|finding| finding.code == FindingCode::InvalidDuration && finding.events.len() == 1)
        .map(|finding| RepairSuggestion {
            event: finding.events[0].clone(),
            class: RepairClass::AuthorReview,
            operation: "review_duration".into(),
            rationale: "Changing object duration can alter chart intent".into(),
        })
        .collect();
    let unresolved_conflicts = findings
        .iter()
        .filter(|finding| finding.code == FindingCode::ConflictingInterval)
        .map(|finding| finding.code)
        .collect();
    ValidationReport {
        findings,
        repairs,
        unresolved_conflicts,
    }
}

fn finding_key(finding: &Finding) -> (Option<u64>, FindingCode, Option<(EventKind, usize)>) {
    let time = finding.timing.start_ms.map(f64::to_bits);
    (
        time,
        finding.code,
        finding
            .events
            .first()
            .map(|event| (event.kind, event.index)),
    )
}

fn event(kind: EventKind, index: usize) -> EventRef {
    EventRef { kind, index }
}
fn finding(
    code: FindingCode,
    events: Vec<EventRef>,
    start_ms: Option<f64>,
    end_ms: Option<f64>,
    message: &str,
) -> Finding {
    Finding {
        code,
        severity: Severity::Error,
        events,
        timing: TimingContext { start_ms, end_ms },
        message: message.into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_lane_duration_timing_and_conflict_with_review_plan() {
        let chart = Chart {
            keys: 2,
            hit_objects: vec![
                mania_parser::HitObject {
                    time: 0,
                    end_time: 100,
                    column: 0,
                    is_hold: true,
                },
                mania_parser::HitObject {
                    time: 50,
                    end_time: 50,
                    column: 0,
                    is_hold: false,
                },
                mania_parser::HitObject {
                    time: 70,
                    end_time: 80,
                    column: 3,
                    is_hold: false,
                },
            ],
            timing_points: vec![mania_parser::TimingPoint {
                time: 0.0,
                beat_length: 0.0,
                uninherited: true,
            }],
            ..Chart::default()
        };
        let report = validate(&chart, &ValidationConfig::default());
        assert_eq!(report.findings.len(), 4);
        assert_eq!(report.repairs.len(), 1);
        assert_eq!(report.repairs[0].class, RepairClass::AuthorReview);
        assert_eq!(
            report.unresolved_conflicts,
            vec![FindingCode::ConflictingInterval]
        );
    }

    #[test]
    fn same_chart_serializes_deterministically() {
        let chart = Chart::default();
        let config = ValidationConfig::default();
        let first = serde_json::to_vec(&validate(&chart, &config)).unwrap();
        let second = serde_json::to_vec(&validate(&chart, &config)).unwrap();
        assert_eq!(first, second);
    }
}
