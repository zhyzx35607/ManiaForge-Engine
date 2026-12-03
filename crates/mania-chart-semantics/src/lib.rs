//! Format-independent semantic validation for parsed mania charts.
//!
//! Findings are sorted by source location when available, then by event id and rule id.
//! Adapting a [`mania_parser::Chart`] preserves stable event ids but that public model does
//! not retain source locations. [`NormalizedChart::from_parser_events`] preserves locations
//! supplied by the parser's streaming event API.

use mania_parser::{Chart, ChartEvent as ParserEvent};
use serde::{Deserialize, Serialize};
use std::{cmp::Ordering, fmt};

pub const MAX_LANE_COUNT: u8 = 32;

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
pub struct NormalizedChart {
    pub lane_count: u8,
    #[serde(default)]
    pub timing_points: Vec<TimingEvent>,
    #[serde(default)]
    pub notes: Vec<NoteEvent>,
}

impl NormalizedChart {
    /// Convert the parser's public chart representation into normalized events.
    /// The parser model has no source locations, so generated ids use stable vector indices.
    pub fn from_chart(chart: &Chart) -> Self {
        Self {
            lane_count: chart.keys,
            timing_points: chart
                .timing_points
                .iter()
                .enumerate()
                .map(|(index, point)| TimingEvent {
                    time_ms: point.time,
                    beat_length_ms: point.beat_length,
                    uninherited: point.uninherited,
                    source: SourceRef::new(format!("timing_points[{index}]")),
                })
                .collect(),
            notes: chart
                .hit_objects
                .iter()
                .enumerate()
                .map(|(index, object)| NoteEvent {
                    time_ms: object.time as f64,
                    end_time_ms: object.end_time as f64,
                    lane: object.column,
                    kind: if object.is_hold {
                        NoteKind::Hold
                    } else {
                        NoteKind::Tap
                    },
                    source: SourceRef::new(format!("hit_objects[{index}]")),
                })
                .collect(),
        }
    }

    /// Build normalized events from parser events, preserving each event's line and column.
    /// Header events are ignored. `lane_count` should come from the parsed chart metadata.
    pub fn from_parser_events(
        lane_count: u8,
        events: impl IntoIterator<Item = ParserEvent>,
    ) -> Self {
        let mut chart = Self {
            lane_count,
            timing_points: Vec::new(),
            notes: Vec::new(),
        };
        for event in events {
            match event {
                ParserEvent::Timing { point, location } => {
                    let index = chart.timing_points.len();
                    chart.timing_points.push(TimingEvent {
                        time_ms: point.time,
                        beat_length_ms: point.beat_length,
                        uninherited: point.uninherited,
                        source: SourceRef::at(
                            format!("timing_points[{index}]"),
                            location.line,
                            location.column,
                        ),
                    });
                }
                ParserEvent::Note { object, location } => {
                    let index = chart.notes.len();
                    chart.notes.push(NoteEvent {
                        time_ms: object.time as f64,
                        end_time_ms: object.end_time as f64,
                        lane: object.column,
                        kind: if object.is_hold {
                            NoteKind::Hold
                        } else {
                            NoteKind::Tap
                        },
                        source: SourceRef::at(
                            format!("hit_objects[{index}]"),
                            location.line,
                            location.column,
                        ),
                    });
                }
                ParserEvent::Header { .. } => {}
            }
        }
        chart
    }
}

impl From<&Chart> for NormalizedChart {
    fn from(chart: &Chart) -> Self {
        Self::from_chart(chart)
    }
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
pub struct TimingEvent {
    pub time_ms: f64,
    pub beat_length_ms: f64,
    pub uninherited: bool,
    pub source: SourceRef,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
pub struct NoteEvent {
    pub time_ms: f64,
    pub end_time_ms: f64,
    /// Lanes use zero-based indices, matching the parser's `HitObject::column`.
    pub lane: u8,
    pub kind: NoteKind,
    pub source: SourceRef,
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum NoteKind {
    Tap,
    Hold,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
pub struct SourceRef {
    /// Stable identifier assigned by the adapter or the caller.
    pub id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub location: Option<SourceLocation>,
}

impl SourceRef {
    pub fn new(id: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            location: None,
        }
    }

    pub fn at(id: impl Into<String>, line: usize, column: usize) -> Self {
        Self {
            id: id.into(),
            location: Some(SourceLocation { line, column }),
        }
    }
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
pub struct SourceLocation {
    pub line: usize,
    pub column: usize,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(default)]
pub struct ValidationConfig {
    pub max_lane_count: u8,
    pub min_time_ms: f64,
    pub max_time_ms: Option<f64>,
    pub timing_discontinuities: bool,
    pub timing_discontinuity_ratio: f64,
    pub overlapping_holds: bool,
    pub lane_transitions: bool,
    pub out_of_range_events: bool,
    pub suspicious_density: bool,
    pub density_window_ms: f64,
    pub max_notes_per_window: usize,
}

impl Default for ValidationConfig {
    fn default() -> Self {
        Self {
            max_lane_count: 18,
            min_time_ms: 0.0,
            max_time_ms: None,
            timing_discontinuities: true,
            timing_discontinuity_ratio: 2.0,
            overlapping_holds: true,
            lane_transitions: true,
            out_of_range_events: true,
            suspicious_density: true,
            density_window_ms: 1_000.0,
            max_notes_per_window: 24,
        }
    }
}

impl ValidationConfig {
    fn validate(&self) -> Result<(), ConfigError> {
        if !(1..=MAX_LANE_COUNT).contains(&self.max_lane_count) {
            return Err(ConfigError(format!(
                "max_lane_count must be between 1 and {MAX_LANE_COUNT}"
            )));
        }
        if !self.min_time_ms.is_finite() {
            return Err(ConfigError("min_time_ms must be finite".into()));
        }
        if self
            .max_time_ms
            .is_some_and(|end| !end.is_finite() || end < self.min_time_ms)
        {
            return Err(ConfigError(
                "max_time_ms must be finite and no earlier than min_time_ms".into(),
            ));
        }
        if !self.timing_discontinuity_ratio.is_finite() || self.timing_discontinuity_ratio <= 1.0 {
            return Err(ConfigError(
                "timing_discontinuity_ratio must be finite and greater than 1".into(),
            ));
        }
        if !self.density_window_ms.is_finite() || self.density_window_ms <= 0.0 {
            return Err(ConfigError(
                "density_window_ms must be finite and greater than 0".into(),
            ));
        }
        if self.max_notes_per_window == 0 {
            return Err(ConfigError(
                "max_notes_per_window must be greater than 0".into(),
            ));
        }
        Ok(())
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ConfigError(String);

impl fmt::Display for ConfigError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

impl std::error::Error for ConfigError {}

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Severity {
    Warning,
    Error,
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum RuleId {
    InvalidLaneCount,
    InvalidTiming,
    InvalidDuration,
    TimingDiscontinuity,
    OverlappingHolds,
    InvalidLaneTransition,
    OutOfRangeEvent,
    SuspiciousDensity,
}

impl RuleId {
    fn name(self) -> &'static str {
        match self {
            Self::InvalidLaneCount => "invalid_lane_count",
            Self::InvalidTiming => "invalid_timing",
            Self::InvalidDuration => "invalid_duration",
            Self::TimingDiscontinuity => "timing_discontinuity",
            Self::OverlappingHolds => "overlapping_holds",
            Self::InvalidLaneTransition => "invalid_lane_transition",
            Self::OutOfRangeEvent => "out_of_range_event",
            Self::SuspiciousDensity => "suspicious_density",
        }
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "snake_case")]
pub enum EventKind {
    Timing,
    Note,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
pub struct EventReference {
    pub kind: EventKind,
    /// Zero-based index within the corresponding timing-point or note vector.
    pub event_index: usize,
    pub source: SourceRef,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
pub struct Finding {
    pub rule_id: RuleId,
    pub severity: Severity,
    pub message: String,
    pub event_refs: Vec<EventReference>,
    pub time_ms: Option<f64>,
    pub measured: Option<f64>,
    pub limit: Option<f64>,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
pub struct ValidationReport {
    pub schema_version: u8,
    pub valid: bool,
    pub findings: Vec<Finding>,
}

pub fn validate(
    chart: &NormalizedChart,
    config: &ValidationConfig,
) -> Result<ValidationReport, ConfigError> {
    config.validate()?;
    let mut findings = Vec::new();

    if chart.lane_count == 0 || chart.lane_count > config.max_lane_count {
        findings.push(make_finding(
            RuleId::InvalidLaneCount,
            Severity::Error,
            "lane count is outside the configured range",
            Vec::new(),
            None,
            Some(f64::from(chart.lane_count)),
            Some(f64::from(config.max_lane_count)),
        ));
    }

    let mut valid_timing = Vec::new();
    for (index, timing) in chart.timing_points.iter().enumerate() {
        let event_ref = timing_reference(index, timing);
        let in_range = if config.out_of_range_events {
            if let Some((measured, limit)) = range_violation(timing.time_ms, timing.time_ms, config)
            {
                findings.push(make_finding(
                    RuleId::OutOfRangeEvent,
                    Severity::Error,
                    "timing point time is outside the configured chart range",
                    vec![event_ref.clone()],
                    finite(timing.time_ms),
                    Some(measured),
                    Some(limit),
                ));
                false
            } else {
                true
            }
        } else {
            true
        };
        if !timing.time_ms.is_finite()
            || !timing.beat_length_ms.is_finite()
            || timing.beat_length_ms == 0.0
            || (timing.uninherited && timing.beat_length_ms < 0.0)
            || (!timing.uninherited && timing.beat_length_ms > 0.0)
        {
            findings.push(make_finding(
                RuleId::InvalidTiming,
                Severity::Error,
                "timing point has a non-finite value, zero beat length, or invalid beat-length sign",
                vec![event_ref],
                finite(timing.time_ms),
                finite(timing.beat_length_ms),
                Some(0.0),
            ));
            continue;
        }
        if timing.uninherited && in_range {
            valid_timing.push((index, timing));
        }
    }

    if config.timing_discontinuities {
        valid_timing.sort_by(|(left_index, left), (right_index, right)| {
            left.time_ms
                .total_cmp(&right.time_ms)
                .then_with(|| left.source.id.cmp(&right.source.id))
                .then(left_index.cmp(right_index))
        });
        for pair in valid_timing.windows(2) {
            let (previous_index, previous) = pair[0];
            let (current_index, current) = pair[1];
            let previous_bpm = 60_000.0 / previous.beat_length_ms;
            let current_bpm = 60_000.0 / current.beat_length_ms;
            let ratio = (previous_bpm / current_bpm).max(current_bpm / previous_bpm);
            if ratio > config.timing_discontinuity_ratio {
                findings.push(make_finding(
                    RuleId::TimingDiscontinuity,
                    Severity::Warning,
                    "consecutive uninherited timing points have a large tempo change",
                    vec![
                        timing_reference(previous_index, previous),
                        timing_reference(current_index, current),
                    ],
                    finite(current.time_ms),
                    Some(ratio),
                    Some(config.timing_discontinuity_ratio),
                ));
            }
        }
    }

    let mut valid_notes = Vec::new();
    for (index, note) in chart.notes.iter().enumerate() {
        let event_ref = note_reference(index, note);
        let mut valid = true;
        if config.out_of_range_events {
            if let Some((measured, limit)) = range_violation(note.time_ms, note.end_time_ms, config)
            {
                findings.push(make_finding(
                    RuleId::OutOfRangeEvent,
                    Severity::Error,
                    "note time or hold end is outside the configured chart range",
                    vec![event_ref.clone()],
                    finite(note.time_ms),
                    Some(measured),
                    Some(limit),
                ));
                valid = false;
            }
        }
        if config.out_of_range_events && note.lane >= chart.lane_count {
            findings.push(make_finding(
                RuleId::OutOfRangeEvent,
                Severity::Error,
                "note lane is outside the chart lane range",
                vec![event_ref.clone()],
                finite(note.time_ms),
                Some(f64::from(note.lane)),
                Some(f64::from(chart.lane_count)),
            ));
            valid = false;
        }
        if !note.time_ms.is_finite()
            || !note.end_time_ms.is_finite()
            || note.end_time_ms < note.time_ms
            || (note.kind == NoteKind::Tap && note.end_time_ms != note.time_ms)
        {
            findings.push(make_finding(
                RuleId::InvalidDuration,
                Severity::Error,
                "note has a non-finite or inconsistent duration",
                vec![event_ref],
                finite(note.time_ms),
                finite(note.end_time_ms),
                Some(finite(note.time_ms).unwrap_or(0.0)),
            ));
            valid = false;
        }
        if valid {
            valid_notes.push((index, note));
        }
    }

    valid_notes.sort_by(|(left_index, left), (right_index, right)| {
        left.time_ms
            .total_cmp(&right.time_ms)
            .then(left.lane.cmp(&right.lane))
            .then_with(|| left.source.id.cmp(&right.source.id))
            .then(left_index.cmp(right_index))
    });

    if config.lane_transitions || config.overlapping_holds {
        validate_lane_sequences(&valid_notes, config, &mut findings);
    }
    if config.suspicious_density {
        validate_density(&valid_notes, config, &mut findings);
    }

    findings.sort_by(compare_findings);
    let valid = findings
        .iter()
        .all(|finding| finding.severity != Severity::Error);
    Ok(ValidationReport {
        schema_version: 1,
        valid,
        findings,
    })
}

fn validate_lane_sequences(
    notes: &[(usize, &NoteEvent)],
    config: &ValidationConfig,
    findings: &mut Vec<Finding>,
) {
    let mut lane_notes = notes.to_vec();
    lane_notes.sort_by(|(left_index, left), (right_index, right)| {
        left.lane
            .cmp(&right.lane)
            .then(left.time_ms.total_cmp(&right.time_ms))
            .then_with(|| left.source.id.cmp(&right.source.id))
            .then(left_index.cmp(right_index))
    });
    let mut current_lane = None;
    let mut active_hold: Option<(usize, &NoteEvent)> = None;
    let mut previous_note: Option<(usize, &NoteEvent)> = None;

    for &(index, note) in &lane_notes {
        if current_lane != Some(note.lane) {
            current_lane = Some(note.lane);
            active_hold = None;
            previous_note = None;
        }

        if let Some((_, hold)) = active_hold {
            if hold.end_time_ms <= note.time_ms {
                active_hold = None;
            }
        }

        if let Some((hold_index, hold)) = active_hold {
            if config.overlapping_holds && note.kind == NoteKind::Hold {
                findings.push(make_finding(
                    RuleId::OverlappingHolds,
                    Severity::Warning,
                    "holds overlap in the same lane",
                    vec![
                        note_reference(hold_index, hold),
                        note_reference(index, note),
                    ],
                    Some(note.time_ms),
                    Some(hold.end_time_ms - note.time_ms),
                    Some(0.0),
                ));
            }
            if config.lane_transitions {
                findings.push(make_finding(
                    RuleId::InvalidLaneTransition,
                    Severity::Error,
                    "note starts before the preceding hold releases this lane",
                    vec![
                        note_reference(hold_index, hold),
                        note_reference(index, note),
                    ],
                    Some(note.time_ms),
                    Some(hold.end_time_ms - note.time_ms),
                    Some(0.0),
                ));
            }
        } else if let Some((previous_index, previous)) = previous_note {
            if config.lane_transitions && previous.time_ms == note.time_ms {
                findings.push(make_finding(
                    RuleId::InvalidLaneTransition,
                    Severity::Error,
                    "multiple notes start in the same lane at the same time",
                    vec![
                        note_reference(previous_index, previous),
                        note_reference(index, note),
                    ],
                    Some(note.time_ms),
                    Some(0.0),
                    Some(0.0),
                ));
            }
        }

        if note.kind == NoteKind::Hold
            && active_hold.is_none_or(|(_, hold)| note.end_time_ms > hold.end_time_ms)
        {
            active_hold = Some((index, note));
        }
        previous_note = Some((index, note));
    }
}

fn validate_density(
    notes: &[(usize, &NoteEvent)],
    config: &ValidationConfig,
    findings: &mut Vec<Finding>,
) {
    let mut left = 0;
    let mut overloaded = false;
    for right in 0..notes.len() {
        while notes[right].1.time_ms - notes[left].1.time_ms > config.density_window_ms {
            left += 1;
        }
        let count = right - left + 1;
        if count > config.max_notes_per_window && !overloaded {
            let first = notes[left].1;
            let last = notes[right].1;
            findings.push(make_finding(
                RuleId::SuspiciousDensity,
                Severity::Warning,
                "note count exceeds the configured density in one time window",
                vec![
                    note_reference(notes[left].0, first),
                    note_reference(notes[right].0, last),
                ],
                Some(last.time_ms),
                Some(count as f64),
                Some(config.max_notes_per_window as f64),
            ));
            overloaded = true;
        }
        if count <= config.max_notes_per_window {
            overloaded = false;
        }
    }
}

fn range_violation(start: f64, end: f64, config: &ValidationConfig) -> Option<(f64, f64)> {
    for time_ms in [start, end] {
        if !time_ms.is_finite() {
            continue;
        }
        if time_ms < config.min_time_ms {
            return Some((time_ms, config.min_time_ms));
        }
        if let Some(maximum) = config.max_time_ms {
            if time_ms > maximum {
                return Some((time_ms, maximum));
            }
        }
    }
    None
}

fn finite(value: f64) -> Option<f64> {
    value.is_finite().then_some(value)
}

fn timing_reference(event_index: usize, timing: &TimingEvent) -> EventReference {
    EventReference {
        kind: EventKind::Timing,
        event_index,
        source: timing.source.clone(),
    }
}

fn note_reference(event_index: usize, note: &NoteEvent) -> EventReference {
    EventReference {
        kind: EventKind::Note,
        event_index,
        source: note.source.clone(),
    }
}

fn make_finding(
    rule_id: RuleId,
    severity: Severity,
    message: &str,
    mut event_refs: Vec<EventReference>,
    time_ms: Option<f64>,
    measured: Option<f64>,
    limit: Option<f64>,
) -> Finding {
    event_refs.sort_by(|left, right| {
        compare_sources(&left.source, &right.source)
            .then(left.kind.cmp(&right.kind))
            .then(left.event_index.cmp(&right.event_index))
    });
    Finding {
        rule_id,
        severity,
        message: message.into(),
        event_refs,
        time_ms,
        measured,
        limit,
    }
}

fn compare_sources(left: &SourceRef, right: &SourceRef) -> Ordering {
    match (&left.location, &right.location) {
        (Some(left_location), Some(right_location)) => left_location
            .line
            .cmp(&right_location.line)
            .then(left_location.column.cmp(&right_location.column))
            .then(left.id.cmp(&right.id)),
        (Some(_), None) => Ordering::Less,
        (None, Some(_)) => Ordering::Greater,
        (None, None) => left.id.cmp(&right.id),
    }
}

fn compare_findings(left: &Finding, right: &Finding) -> Ordering {
    match (left.event_refs.first(), right.event_refs.first()) {
        (Some(left_ref), Some(right_ref)) => compare_sources(&left_ref.source, &right_ref.source),
        (Some(_), None) => Ordering::Less,
        (None, Some(_)) => Ordering::Greater,
        (None, None) => Ordering::Equal,
    }
    .then(left.rule_id.name().cmp(right.rule_id.name()))
    .then_with(|| match (left.time_ms, right.time_ms) {
        (Some(left_time), Some(right_time)) => left_time.total_cmp(&right_time),
        (Some(_), None) => Ordering::Less,
        (None, Some(_)) => Ordering::Greater,
        (None, None) => Ordering::Equal,
    })
    .then_with(|| {
        left.event_refs
            .iter()
            .map(|event_ref| (&event_ref.source.id, event_ref.kind, event_ref.event_index))
            .cmp(
                right
                    .event_refs
                    .iter()
                    .map(|event_ref| (&event_ref.source.id, event_ref.kind, event_ref.event_index)),
            )
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn note(id: &str, time_ms: f64, lane: u8) -> NoteEvent {
        NoteEvent {
            time_ms,
            end_time_ms: time_ms,
            lane,
            kind: NoteKind::Tap,
            source: SourceRef::new(id),
        }
    }

    #[test]
    fn parser_adapters_preserve_representation_and_streaming_locations() {
        let parsed = mania_parser::parse(
            "osu file format v14\n[General]\nMode: 3\n[Difficulty]\nCircleSize: 4\n[TimingPoints]\n0,500,4,2,0,100,1,0\n[HitObjects]\n64,192,250,1,0,0:0:0:0:\n",
        )
        .unwrap();
        let normalized = NormalizedChart::from(&parsed);
        assert_eq!(normalized.lane_count, 4);
        assert_eq!(normalized.notes[0].source.id, "hit_objects[0]");
        assert_eq!(normalized.notes[0].source.location, None);

        let (events, _) = mania_parser::parse_reader(
            &mut "osu file format v14\n[General]\nMode: 3\n[Difficulty]\nCircleSize: 4\n[TimingPoints]\n0,500,4,2,0,100,1,0\n[HitObjects]\n64,192,250,1,0,0:0:0:0:\n".as_bytes(),
            mania_parser::ParserLimits::default(),
        )
        .unwrap();
        let sourced = NormalizedChart::from_parser_events(4, events);
        assert_eq!(
            sourced.notes[0].source.location,
            Some(SourceLocation { line: 9, column: 1 })
        );
        assert_eq!(
            sourced.timing_points[0].source.location,
            Some(SourceLocation { line: 7, column: 1 })
        );
    }

    #[test]
    fn reports_playable_warnings_and_structural_errors_with_sources() {
        let chart = NormalizedChart {
            lane_count: 2,
            timing_points: vec![
                TimingEvent {
                    time_ms: 0.0,
                    beat_length_ms: 500.0,
                    uninherited: true,
                    source: SourceRef::at("timing:0", 4, 1),
                },
                TimingEvent {
                    time_ms: 1_000.0,
                    beat_length_ms: 100.0,
                    uninherited: true,
                    source: SourceRef::at("timing:1", 5, 1),
                },
            ],
            notes: vec![
                NoteEvent {
                    time_ms: 0.0,
                    end_time_ms: 0.0,
                    lane: 0,
                    kind: NoteKind::Tap,
                    source: SourceRef::at("note:0", 10, 1),
                },
                NoteEvent {
                    time_ms: 100.0,
                    end_time_ms: 100.0,
                    lane: 1,
                    kind: NoteKind::Tap,
                    source: SourceRef::at("note:1", 11, 1),
                },
                note("invalid-lane", 200.0, 2),
            ],
        };
        let report = validate(&chart, &ValidationConfig::default()).unwrap();
        assert!(!report.valid);
        assert_eq!(report.findings.len(), 2);
        assert_eq!(report.findings[0].rule_id, RuleId::TimingDiscontinuity);
        assert_eq!(report.findings[0].severity, Severity::Warning);
        assert_eq!(
            report.findings[0].event_refs[1]
                .source
                .location
                .as_ref()
                .unwrap()
                .line,
            5
        );
        assert_eq!(report.findings[1].rule_id, RuleId::OutOfRangeEvent);
        assert_eq!(report.findings[1].severity, Severity::Error);
        assert_eq!(report.findings[1].event_refs[0].source.id, "invalid-lane");
    }

    #[test]
    fn flags_hold_interruption_and_configurable_density() {
        let chart = NormalizedChart {
            lane_count: 2,
            timing_points: Vec::new(),
            notes: vec![
                NoteEvent {
                    time_ms: 0.0,
                    end_time_ms: 1_000.0,
                    lane: 0,
                    kind: NoteKind::Hold,
                    source: SourceRef::new("hold"),
                },
                note("tap", 500.0, 0),
                note("tap-2", 600.0, 1),
            ],
        };
        let config = ValidationConfig {
            max_notes_per_window: 1,
            ..ValidationConfig::default()
        };
        let report = validate(&chart, &config).unwrap();
        assert!(report
            .findings
            .iter()
            .any(|finding| finding.rule_id == RuleId::InvalidLaneTransition));
        assert!(report
            .findings
            .iter()
            .any(|finding| finding.rule_id == RuleId::SuspiciousDensity));
    }

    #[test]
    fn clean_chart_has_stable_json_and_recoverable_chart_keeps_warning_severity() {
        let clean = NormalizedChart {
            lane_count: 4,
            timing_points: vec![TimingEvent {
                time_ms: 0.0,
                beat_length_ms: 500.0,
                uninherited: true,
                source: SourceRef::new("timing:0"),
            }],
            notes: vec![note("note:0", 0.0, 0)],
        };
        let clean_report = validate(&clean, &ValidationConfig::default()).unwrap();
        let clean_json = serde_json::to_string(&clean_report).unwrap();
        assert_eq!(
            clean_json,
            r#"{"schema_version":1,"valid":true,"findings":[]}"#
        );
        assert_eq!(clean_json, serde_json::to_string(&clean_report).unwrap());

        let recoverable = NormalizedChart {
            lane_count: 4,
            timing_points: vec![
                TimingEvent {
                    time_ms: 0.0,
                    beat_length_ms: 500.0,
                    uninherited: true,
                    source: SourceRef::at("timing:0", 4, 1),
                },
                TimingEvent {
                    time_ms: 1_000.0,
                    beat_length_ms: 100.0,
                    uninherited: true,
                    source: SourceRef::at("timing:1", 5, 1),
                },
            ],
            notes: vec![note("note:0", 0.0, 0)],
        };
        let warning_report = validate(&recoverable, &ValidationConfig::default()).unwrap();
        assert!(warning_report.valid);
        assert_eq!(warning_report.findings.len(), 1);
        assert_eq!(warning_report.findings[0].severity, Severity::Warning);
        assert_eq!(
            warning_report.findings[0].event_refs[1].source.location,
            Some(SourceLocation { line: 5, column: 1 })
        );
        let warning_json = serde_json::to_string(&warning_report).unwrap();
        assert_eq!(
            warning_json,
            serde_json::to_string(&warning_report).unwrap()
        );
        assert!(warning_json.contains("\"rule_id\":\"timing_discontinuity\""));
        assert!(warning_json.contains("\"severity\":\"warning\""));
    }

    #[test]
    fn lane_checks_follow_each_lane_across_other_lanes_and_keep_event_indices() {
        let repeated_source = SourceRef::at("same-row-id", 10, 1);
        let chart = NormalizedChart {
            lane_count: 2,
            timing_points: Vec::new(),
            notes: vec![
                NoteEvent {
                    time_ms: 0.0,
                    end_time_ms: 1_000.0,
                    lane: 0,
                    kind: NoteKind::Hold,
                    source: repeated_source.clone(),
                },
                note("lane-one", 100.0, 1),
                NoteEvent {
                    time_ms: 500.0,
                    end_time_ms: 500.0,
                    lane: 0,
                    kind: NoteKind::Tap,
                    source: repeated_source,
                },
            ],
        };
        let report = validate(&chart, &ValidationConfig::default()).unwrap();
        let transition = report
            .findings
            .iter()
            .find(|finding| finding.rule_id == RuleId::InvalidLaneTransition)
            .unwrap();
        assert_eq!(transition.event_refs.len(), 2);
        assert_eq!(transition.event_refs[0].event_index, 0);
        assert_eq!(transition.event_refs[1].event_index, 2);

        let config = ValidationConfig {
            max_lane_count: 1,
            lane_transitions: false,
            ..ValidationConfig::default()
        };
        let report = validate(&chart, &config).unwrap();
        assert_eq!(report.findings.len(), 1);
        assert_eq!(report.findings[0].rule_id, RuleId::InvalidLaneCount);
    }
}
