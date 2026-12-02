use mania_parser::{parse_report, Chart, Metadata};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, fmt};

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq)]
pub struct CanonicalTimingPoint {
    pub time_ms: f64,
    pub beat_length_ms: f64,
    pub uninherited: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum LaneEvent {
    Tap {
        time_ms: i64,
        lane: u8,
    },
    Hold {
        start_ms: i64,
        end_ms: i64,
        lane: u8,
    },
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct LongNoteInterval {
    pub lane: u8,
    pub start_ms: i64,
    pub end_ms: i64,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct CanonicalChart {
    pub schema_version: u8,
    pub keys: u8,
    pub metadata: Metadata,
    pub timing_points: Vec<CanonicalTimingPoint>,
    pub events: Vec<LaneEvent>,
    pub long_notes: Vec<LongNoteInterval>,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DiagnosticCode {
    MalformedTiming,
    LaneCountMismatch,
    OverlappingHolds,
    UnsupportedConstruct,
    ParserDiagnostic,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct Diagnostic {
    pub code: DiagnosticCode,
    pub message: String,
    pub line: Option<usize>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct NormalizationReport {
    pub chart: CanonicalChart,
    pub diagnostics: Vec<Diagnostic>,
}

#[derive(Debug)]
pub struct CanonicalizeError(pub String);
impl fmt::Display for CanonicalizeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}
impl std::error::Error for CanonicalizeError {}

impl CanonicalChart {
    pub fn validate(&self) -> Result<(), CanonicalizeError> {
        if !(1..=18).contains(&self.keys) {
            return Err(CanonicalizeError(
                "lane count must be between 1 and 18".into(),
            ));
        }
        if self.timing_points.iter().any(|p| {
            !p.time_ms.is_finite() || !p.beat_length_ms.is_finite() || p.beat_length_ms == 0.0
        }) {
            return Err(CanonicalizeError(
                "timing values must be finite and beat length nonzero".into(),
            ));
        }
        let mut intervals = BTreeMap::<u8, Vec<(i64, i64)>>::new();
        for event in &self.events {
            let (lane, start, end) = match event {
                LaneEvent::Tap { time_ms, lane } => (*lane, *time_ms, *time_ms),
                LaneEvent::Hold {
                    start_ms,
                    end_ms,
                    lane,
                } => (*lane, *start_ms, *end_ms),
            };
            if lane >= self.keys || end < start {
                return Err(CanonicalizeError(
                    "lane event has invalid lane or time range".into(),
                ));
            }
        }
        for note in &self.long_notes {
            if note.lane >= self.keys || note.end_ms < note.start_ms {
                return Err(CanonicalizeError(
                    "long note has invalid lane or time range".into(),
                ));
            }
            intervals
                .entry(note.lane)
                .or_default()
                .push((note.start_ms, note.end_ms));
        }
        if intervals.values_mut().any(|v| {
            v.sort_unstable();
            v.windows(2).any(|w| w[1].0 < w[0].1)
        }) {
            return Err(CanonicalizeError(
                "long notes overlap in the same lane".into(),
            ));
        }
        Ok(())
    }
    pub fn normalize_order(&mut self) {
        self.timing_points.sort_by(|a, b| {
            a.time_ms
                .total_cmp(&b.time_ms)
                .then_with(|| b.uninherited.cmp(&a.uninherited))
        });
        self.events.sort_by_key(event_key);
        self.long_notes
            .sort_by_key(|n| (n.start_ms, n.lane, n.end_ms));
    }
    pub fn from_chart(chart: Chart) -> Result<NormalizationReport, CanonicalizeError> {
        let mut diagnostics = Vec::new();
        if chart.keys == 0 {
            diagnostics.push(Diagnostic {
                code: DiagnosticCode::LaneCountMismatch,
                message: "chart has no declared lanes".into(),
                line: None,
            });
        }
        let mut events = Vec::with_capacity(chart.hit_objects.len());
        let mut long_notes = Vec::new();
        for object in chart.hit_objects {
            if object.column >= chart.keys {
                diagnostics.push(Diagnostic {
                    code: DiagnosticCode::LaneCountMismatch,
                    message: format!(
                        "object lane {} is outside declared lane count {}",
                        object.column, chart.keys
                    ),
                    line: None,
                });
                continue;
            }
            if object.is_hold {
                let interval = LongNoteInterval {
                    lane: object.column,
                    start_ms: object.time,
                    end_ms: object.end_time,
                };
                long_notes.push(interval.clone());
                events.push(LaneEvent::Hold {
                    start_ms: object.time,
                    end_ms: object.end_time,
                    lane: object.column,
                });
            } else {
                events.push(LaneEvent::Tap {
                    time_ms: object.time,
                    lane: object.column,
                });
            }
        }
        let mut canonical = Self {
            schema_version: 1,
            keys: chart.keys,
            metadata: chart.metadata,
            timing_points: chart
                .timing_points
                .into_iter()
                .map(|p| CanonicalTimingPoint {
                    time_ms: p.time,
                    beat_length_ms: p.beat_length,
                    uninherited: p.uninherited,
                })
                .collect(),
            events,
            long_notes,
        };
        canonical.normalize_order();
        for p in &canonical.timing_points {
            if !p.time_ms.is_finite() || !p.beat_length_ms.is_finite() || p.beat_length_ms == 0.0 {
                diagnostics.push(Diagnostic {
                    code: DiagnosticCode::MalformedTiming,
                    message: "timing point has non-finite value or zero beat length".into(),
                    line: None,
                });
            }
        }
        let mut by_lane = BTreeMap::<u8, Vec<(i64, i64)>>::new();
        for n in &canonical.long_notes {
            by_lane
                .entry(n.lane)
                .or_default()
                .push((n.start_ms, n.end_ms));
        }
        for intervals in by_lane.values_mut() {
            intervals.sort_unstable();
            if intervals.windows(2).any(|w| w[1].0 < w[0].1) {
                diagnostics.push(Diagnostic {
                    code: DiagnosticCode::OverlappingHolds,
                    message: "holds overlap in the same lane".into(),
                    line: None,
                });
            }
        }
        Ok(NormalizationReport {
            chart: canonical,
            diagnostics,
        })
    }
}

fn event_key(e: &LaneEvent) -> (i64, u8, u8, i64) {
    match e {
        LaneEvent::Tap { time_ms, lane } => (*time_ms, *lane, 0, *time_ms),
        LaneEvent::Hold {
            start_ms,
            end_ms,
            lane,
        } => (*start_ms, *lane, 1, *end_ms),
    }
}

pub fn normalize_osu(input: &str) -> Result<NormalizationReport, CanonicalizeError> {
    let parsed = parse_report(input);
    let chart = parsed.chart.ok_or_else(|| {
        CanonicalizeError(
            parsed
                .diagnostics
                .first()
                .map_or("invalid osu!mania chart".into(), |d| d.message.clone()),
        )
    })?;
    let mut report = CanonicalChart::from_chart(chart)?;
    for d in parsed.diagnostics {
        report.diagnostics.push(Diagnostic {
            code: DiagnosticCode::ParserDiagnostic,
            message: d.message,
            line: Some(d.location.line),
        });
    }
    add_unsupported_metadata(input, &mut report.diagnostics);
    Ok(report)
}

pub fn normalize_json(input: &str) -> Result<NormalizationReport, CanonicalizeError> {
    let chart = match serde_json::from_str::<CanonicalChart>(input) {
        Ok(chart) => chart,
        Err(chart_error) => serde_json::from_str::<NormalizationReport>(input)
            .map(|report| report.chart)
            .map_err(|_| CanonicalizeError(format!("invalid canonical JSON: {chart_error}")))?,
    };
    if chart.schema_version != 1 {
        return Err(CanonicalizeError(format!(
            "unsupported schema version {}",
            chart.schema_version
        )));
    }
    chart.validate()?;
    Ok(NormalizationReport {
        chart,
        diagnostics: Vec::new(),
    })
}

fn add_unsupported_metadata(input: &str, diagnostics: &mut Vec<Diagnostic>) {
    let mut section = "";
    for (idx, raw) in input.lines().enumerate() {
        let line = raw.trim();
        if line.starts_with('[') && line.ends_with(']') {
            section = &line[1..line.len() - 1];
            continue;
        }
        if line.is_empty() || line.starts_with("//") || line.starts_with("osu file format v") {
            continue;
        }
        let known_section = matches!(
            section,
            "General" | "Metadata" | "Difficulty" | "TimingPoints" | "HitObjects"
        );
        let unknown_key = match (section, line.split_once(':')) {
            ("General", Some((key, _))) => !matches!(
                key.trim(),
                "Mode"
                    | "AudioFilename"
                    | "AudioLeadIn"
                    | "PreviewTime"
                    | "Countdown"
                    | "SampleSet"
                    | "StackLeniency"
                    | "LetterboxInBreaks"
                    | "WidescreenStoryboard"
            ),
            ("Metadata", Some((key, _))) => !matches!(
                key.trim(),
                "Title"
                    | "TitleUnicode"
                    | "Artist"
                    | "ArtistUnicode"
                    | "Creator"
                    | "Version"
                    | "Source"
                    | "Tags"
                    | "BeatmapID"
                    | "BeatmapSetID"
            ),
            ("Difficulty", Some((key, _))) => !matches!(
                key.trim(),
                "HPDrainRate"
                    | "CircleSize"
                    | "OverallDifficulty"
                    | "ApproachRate"
                    | "SliderMultiplier"
                    | "SliderTickRate"
            ),
            _ => false,
        };
        if !known_section || unknown_key {
            diagnostics.push(Diagnostic {
                code: DiagnosticCode::UnsupportedConstruct,
                message: format!("unrepresented construct in {section}"),
                line: Some(idx + 1),
            });
        }
    }
}

pub fn summary(chart: &CanonicalChart) -> Summary {
    Summary {
        keys: chart.keys,
        timing_points: chart.timing_points.len(),
        taps: chart
            .events
            .iter()
            .filter(|e| matches!(e, LaneEvent::Tap { .. }))
            .count(),
        holds: chart.long_notes.len(),
    }
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Summary {
    pub keys: u8,
    pub timing_points: usize,
    pub taps: usize,
    pub holds: usize,
}

#[cfg(test)]
mod tests {
    use super::*;
    const FIXTURE: &str = include_str!("../fixtures/synthetic.osu");
    #[test]
    fn preserves_timing_and_explicit_long_note_endpoints() {
        let report = normalize_osu(FIXTURE).unwrap();
        assert_eq!(report.chart.timing_points.len(), 2);
        assert_eq!(
            report.chart.long_notes,
            vec![LongNoteInterval {
                lane: 1,
                start_ms: 200,
                end_ms: 900
            }]
        );
        assert_eq!(
            summary(&report.chart),
            Summary {
                keys: 4,
                timing_points: 2,
                taps: 1,
                holds: 1
            }
        );
        report.chart.validate().unwrap();
    }
    #[test]
    fn overlapping_holds_are_diagnosed_and_validation_rejects_them() {
        let input = FIXTURE.replace(
            "192,192,200,128,0,900",
            "192,192,200,128,0,900\n192,192,800,128,0,1000",
        );
        let report = normalize_osu(&input).unwrap();
        assert!(report
            .diagnostics
            .iter()
            .any(|diagnostic| diagnostic.code == DiagnosticCode::OverlappingHolds));
        assert!(report.chart.validate().is_err());
    }
}
