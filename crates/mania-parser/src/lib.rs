use serde::{Deserialize, Serialize};
use std::{
    fmt,
    io::{self, Read},
    str::FromStr,
};

pub const MAX_INPUT_BYTES: usize = 16 * 1024 * 1024;

/// Resource limits for incremental parsing. Defaults match the batch input bound.
#[derive(Clone, Debug)]
pub struct ParserLimits {
    pub max_input_bytes: usize,
    pub max_sections: usize,
    pub max_line_bytes: usize,
    pub max_diagnostics: usize,
    pub max_events: usize,
}
impl Default for ParserLimits {
    fn default() -> Self {
        Self {
            max_input_bytes: MAX_INPUT_BYTES,
            max_sections: 256,
            max_line_bytes: 64 * 1024,
            max_diagnostics: 1_000,
            max_events: 1_000_000,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum ChartEvent {
    Header {
        version: u8,
        section: String,
        key: String,
        value: String,
        location: SourceLocation,
    },
    Timing {
        point: TimingPoint,
        location: SourceLocation,
    },
    Note {
        object: HitObject,
        location: SourceLocation,
    },
}

/// Incremental line parser. `push` accepts arbitrary byte boundaries and only retains
/// the current line. `finish` diagnoses an incomplete UTF-8 sequence or finalizes input.
pub struct StreamingParser {
    limits: ParserLimits,
    pending: Vec<u8>,
    offset: usize,
    line: usize,
    section: String,
    sections: usize,
    events: usize,
    keys: u8,
    version: Option<u8>,
    mode: Option<u8>,
    saw_keys: bool,
    discarding_line: bool,
    finished: bool,
    diagnostics: Vec<Diagnostic>,
}
impl StreamingParser {
    pub fn new(limits: ParserLimits) -> Self {
        Self {
            limits,
            pending: Vec::new(),
            offset: 0,
            line: 1,
            section: String::new(),
            sections: 0,
            events: 0,
            keys: 4,
            version: None,
            mode: None,
            saw_keys: false,
            discarding_line: false,
            finished: false,
            diagnostics: Vec::new(),
        }
    }
    pub fn push(&mut self, bytes: &[u8]) -> Vec<ChartEvent> {
        if self.finished {
            return Vec::new();
        }
        let mut events = Vec::new();
        for &byte in bytes {
            if self.offset.saturating_add(self.pending.len()) >= self.limits.max_input_bytes {
                self.push_diagnostic(diag(
                    DiagnosticCode::InputTooLarge,
                    "input exceeds configured byte limit",
                    self.line,
                    1,
                ));
                self.finished = true;
                break;
            }
            self.offset = self.offset.saturating_add(1);
            if byte == b'\n' {
                let mut raw = std::mem::take(&mut self.pending);
                if raw.last() == Some(&b'\r') {
                    raw.pop();
                }
                if !self.discarding_line {
                    self.parse_line(&raw, &mut events);
                }
                self.discarding_line = false;
                self.line += 1;
            } else {
                if !self.discarding_line && self.pending.len() >= self.limits.max_line_bytes {
                    self.push_diagnostic(diag(
                        DiagnosticCode::LineTooLong,
                        "line exceeds configured byte limit",
                        self.line,
                        self.limits.max_line_bytes + 1,
                    ));
                    self.pending.clear();
                    self.discarding_line = true;
                } else if !self.discarding_line {
                    self.pending.push(byte);
                }
            }
        }
        events
    }
    fn push_diagnostic(&mut self, diagnostic: Diagnostic) {
        if self.diagnostics.len() < self.limits.max_diagnostics {
            self.diagnostics.push(diagnostic);
        }
    }
    pub fn push_with<F: FnMut(ChartEvent)>(&mut self, bytes: &[u8], mut emit: F) {
        for event in self.push(bytes) {
            emit(event);
        }
    }
    fn parse_line(&mut self, bytes: &[u8], events: &mut Vec<ChartEvent>) {
        let Ok(raw) = std::str::from_utf8(bytes) else {
            self.push_diagnostic(diag(
                DiagnosticCode::MalformedValue,
                "invalid UTF-8 in input",
                self.line,
                1,
            ));
            return;
        };
        let line = raw.trim();
        if line.is_empty() || line.starts_with("//") {
            return;
        }
        let location = SourceLocation {
            line: self.line,
            column: 1,
        };
        if let Some(v) = line
            .strip_prefix("osu file format v")
            .and_then(|v| v.parse::<u8>().ok())
        {
            self.version = Some(v);
            events.push(ChartEvent::Header {
                version: v,
                section: String::new(),
                key: "format_version".into(),
                value: v.to_string(),
                location,
            });
            return;
        }
        if line.starts_with('[') && line.ends_with(']') {
            self.sections += 1;
            if self.sections > self.limits.max_sections {
                self.push_diagnostic(diag(
                    DiagnosticCode::SectionLimit,
                    "section count exceeds configured limit",
                    self.line,
                    1,
                ));
                return;
            }
            self.section = line[1..line.len() - 1].into();
            return;
        }
        if matches!(self.section.as_str(), "General" | "Difficulty" | "Metadata") {
            if let Some((key, value)) = line.split_once(':') {
                let key = key.trim();
                let value = value.trim();
                if self.section == "General" && key == "Mode" {
                    self.mode = value.parse().ok();
                }
                if self.section == "Difficulty" && key == "CircleSize" {
                    if let Ok(keys) = value.parse::<u8>() {
                        self.keys = keys;
                        self.saw_keys = true;
                    }
                }
                events.push(ChartEvent::Header {
                    version: 0,
                    section: self.section.clone(),
                    key: key.into(),
                    value: value.into(),
                    location,
                });
            } else if !line.starts_with("//") {
                self.push_diagnostic(diag(
                    DiagnosticCode::MalformedValue,
                    "expected key:value",
                    self.line,
                    1,
                ));
            }
        } else if self.section == "TimingPoints" {
            if self.events >= self.limits.max_events {
                self.push_diagnostic(diag(
                    DiagnosticCode::EventLimit,
                    "event count exceeds configured limit",
                    self.line,
                    1,
                ));
                return;
            }
            if let Some(point) = parse_timing_line(line) {
                self.events += 1;
                events.push(ChartEvent::Timing { point, location });
            } else {
                self.push_diagnostic(diag(
                    DiagnosticCode::MalformedValue,
                    "malformed timing point",
                    self.line,
                    1,
                ));
            }
        } else if self.section == "HitObjects" {
            if self.events >= self.limits.max_events {
                self.push_diagnostic(diag(
                    DiagnosticCode::EventLimit,
                    "event count exceeds configured limit",
                    self.line,
                    1,
                ));
                return;
            }
            if let Some(object) = parse_note_line(line, self.keys) {
                self.events += 1;
                events.push(ChartEvent::Note { object, location });
            } else {
                self.push_diagnostic(diag(
                    DiagnosticCode::MalformedValue,
                    "malformed hit object",
                    self.line,
                    1,
                ));
            }
        }
    }
    pub fn finish(&mut self) -> Vec<ChartEvent> {
        if self.finished {
            return Vec::new();
        }
        self.finished = true;
        let mut events = Vec::new();
        if !self.pending.is_empty() {
            let pending = std::mem::take(&mut self.pending);
            if !self.discarding_line {
                self.parse_line(&pending, &mut events);
            }
        }
        for (condition, message) in [
            (self.version.is_none(), "missing osu file format version"),
            (self.mode.is_none(), "missing General Mode field"),
            (
                self.mode.is_some_and(|mode| mode != 3),
                "unsupported beatmap mode",
            ),
            (
                !self.saw_keys || !(1..=18).contains(&self.keys),
                "CircleSize must be between 1 and 18",
            ),
        ] {
            if condition {
                self.push_diagnostic(diag(DiagnosticCode::MissingRequired, message, 1, 1));
            }
        }
        events
    }
    pub fn finish_with<F: FnMut(ChartEvent)>(&mut self, mut emit: F) {
        for event in self.finish() {
            emit(event);
        }
    }
    pub fn diagnostics(&self) -> &[Diagnostic] {
        &self.diagnostics
    }
    pub fn bytes_consumed(&self) -> usize {
        self.offset
    }
}

pub fn parse_reader<R: Read>(
    reader: &mut R,
    limits: ParserLimits,
) -> io::Result<(Vec<ChartEvent>, Vec<Diagnostic>)> {
    let mut parser = StreamingParser::new(limits);
    let mut all = Vec::new();
    let mut buffer = [0u8; 8192];
    loop {
        let count = reader.read(&mut buffer)?;
        if count == 0 {
            break;
        }
        all.extend(parser.push(&buffer[..count]));
        if parser.finished {
            break;
        }
    }
    all.extend(parser.finish());
    Ok((all, parser.diagnostics().to_vec()))
}

pub fn parse_reader_with<R: Read, F: FnMut(ChartEvent)>(
    reader: &mut R,
    limits: ParserLimits,
    mut emit: F,
) -> io::Result<Vec<Diagnostic>> {
    let mut parser = StreamingParser::new(limits);
    let mut buffer = [0u8; 8192];
    loop {
        let count = reader.read(&mut buffer)?;
        if count == 0 {
            break;
        }
        parser.push_with(&buffer[..count], &mut emit);
    }
    parser.finish_with(emit);
    Ok(parser.diagnostics().to_vec())
}

fn parse_timing_line(line: &str) -> Option<TimingPoint> {
    let p: Vec<_> = line.split(',').map(str::trim).collect();
    let time = p.first()?.parse::<f64>().ok().filter(|x| x.is_finite())?;
    let beat_length = p
        .get(1)?
        .parse::<f64>()
        .ok()
        .filter(|x| x.is_finite() && *x != 0.0)?;
    let uninherited = match p.get(6).copied() {
        Some("0") => false,
        Some("1") | None => true,
        _ => return None,
    };
    Some(TimingPoint {
        time,
        beat_length,
        uninherited,
    })
}
fn parse_note_line(line: &str, keys: u8) -> Option<HitObject> {
    let p: Vec<_> = line.split(',').map(str::trim).collect();
    let x = p
        .first()?
        .parse::<f64>()
        .ok()
        .filter(|x| x.is_finite() && (0.0..512.0).contains(x))?;
    let time = p.get(2)?.parse::<i64>().ok()?;
    let ty = p.get(3)?.parse::<u16>().ok()?;
    if ty & !(1 | 2 | 4 | 8 | 128) != 0 || ty & (2 | 8) != 0 || (ty & 1 == 0 && ty & 128 == 0) {
        return None;
    }
    let is_hold = ty & 128 != 0;
    let end_time = if is_hold {
        p.get(5)?.split(':').next()?.parse().ok()?
    } else {
        time
    };
    if end_time < time || keys == 0 {
        return None;
    }
    let column = ((x * f64::from(keys) / 512.0).floor() as u8).min(keys.saturating_sub(1));
    Some(HitObject {
        time,
        end_time,
        column,
        is_hold,
    })
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct Metadata {
    pub title: String,
    pub artist: String,
    pub creator: String,
    pub version: String,
    pub source: String,
}
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq)]
pub struct TimingPoint {
    pub time: f64,
    pub beat_length: f64,
    pub uninherited: bool,
}
impl TimingPoint {
    pub fn bpm(&self) -> Option<f64> {
        (self.uninherited && self.beat_length > 0.0).then_some(60000.0 / self.beat_length)
    }
    pub fn sv(&self) -> Option<f64> {
        (!self.uninherited && self.beat_length < 0.0).then_some(-100.0 / self.beat_length)
    }
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct HitObject {
    pub time: i64,
    pub end_time: i64,
    pub column: u8,
    pub is_hold: bool,
}
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Chart {
    pub version: u8,
    pub keys: u8,
    pub metadata: Metadata,
    pub timing_points: Vec<TimingPoint>,
    pub hit_objects: Vec<HitObject>,
    pub warnings: Vec<String>,
}
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct SourceLocation {
    pub line: usize,
    pub column: usize,
}
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DiagnosticCode {
    MalformedValue,
    DuplicateField,
    UnsupportedMode,
    UnsupportedObject,
    InvalidRelationship,
    MissingRequired,
    InputTooLarge,
    LineTooLong,
    DiagnosticLimit,
    SectionLimit,
    EventLimit,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Severity {
    Warning,
    Error,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct Diagnostic {
    pub severity: Severity,
    pub code: DiagnosticCode,
    pub message: String,
    pub location: SourceLocation,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct ParseReport {
    pub schema_version: u8,
    pub chart: Option<Chart>,
    pub diagnostics: Vec<Diagnostic>,
}
#[derive(Debug)]
pub struct ParseError(pub String);
impl fmt::Display for ParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}
impl std::error::Error for ParseError {}
impl FromStr for Chart {
    type Err = ParseError;
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        parse(s)
    }
}

/// Parse a bounded osu!mania text file. Recoverable line errors are returned in `chart.warnings`;
/// use `parse_report` when source locations and diagnostic categories are needed.
pub fn parse(input: &str) -> Result<Chart, ParseError> {
    let report = parse_report(input);
    match report.chart {
        Some(chart) => Ok(chart),
        None => Err(ParseError(
            report
                .diagnostics
                .first()
                .map(|d| d.message.clone())
                .unwrap_or_else(|| "invalid beatmap".into()),
        )),
    }
}

pub fn parse_report(input: &str) -> ParseReport {
    parse_report_with_limits(input, &ParserLimits::default())
}

pub fn parse_report_with_limits(input: &str, limits: &ParserLimits) -> ParseReport {
    let mut diagnostics = Vec::new();
    if input.len() > limits.max_input_bytes {
        diagnostics.push(diag(
            DiagnosticCode::InputTooLarge,
            format!("input exceeds {} byte limit", limits.max_input_bytes),
            1,
            1,
        ));
        return ParseReport {
            schema_version: 1,
            chart: None,
            diagnostics,
        };
    }
    let mut chart = Chart {
        version: 14,
        ..Chart::default()
    };
    let mut section = String::new();
    let mut mode = None;
    let mut saw_version = false;
    let mut section_count = 0usize;
    let mut fields = std::collections::HashSet::new();
    let mut object_order = 0usize;
    let mut timing_order = 0usize;
    let mut object_rows = Vec::new();
    let mut timing_rows = Vec::new();
    for (index, raw) in input.lines().enumerate() {
        let line_no = index + 1;
        if diagnostics.len() >= limits.max_diagnostics {
            break;
        }
        if raw.len() > limits.max_line_bytes {
            diagnostics.push(diag(
                DiagnosticCode::LineTooLong,
                "line exceeds configured byte limit",
                line_no,
                limits.max_line_bytes + 1,
            ));
            continue;
        }
        let line = raw.trim();
        if line.is_empty() || line.starts_with("//") {
            continue;
        }
        if line.starts_with("osu file format v") {
            let parsed = line
                .strip_prefix("osu file format v")
                .and_then(|v| v.parse::<u8>().ok());
            match parsed {
                Some(v) => {
                    chart.version = v;
                    saw_version = true;
                }
                None => diagnostics.push(diag(
                    DiagnosticCode::MalformedValue,
                    "invalid format version",
                    line_no,
                    1,
                )),
            }
            continue;
        }
        if line.starts_with('[') && line.ends_with(']') {
            section_count += 1;
            if section_count > limits.max_sections {
                diagnostics.push(diag(
                    DiagnosticCode::SectionLimit,
                    "section count exceeds configured limit",
                    line_no,
                    1,
                ));
                section.clear();
                continue;
            }
            section = line[1..line.len() - 1].to_owned();
            continue;
        }
        let result = (|| -> Result<(), Diagnostic> {
            match section.as_str() {
                "General" | "Difficulty" | "Metadata" => {
                    let Some((key, value)) = line.split_once(':') else {
                        return Err(diag(
                            DiagnosticCode::MalformedValue,
                            "expected key:value",
                            line_no,
                            1,
                        ));
                    };
                    let key = key.trim();
                    let value = value.trim();
                    let known = match section.as_str() {
                        "General" => key == "Mode",
                        "Difficulty" => key == "CircleSize",
                        _ => matches!(key, "Title" | "Artist" | "Creator" | "Version" | "Source"),
                    };
                    if !known {
                        return Ok(());
                    }
                    let identity = format!("{}:{key}", section);
                    if !fields.insert(identity) {
                        return Err(diag(
                            DiagnosticCode::DuplicateField,
                            format!("duplicate {key} field"),
                            line_no,
                            1,
                        ));
                    }
                    match (section.as_str(), key) {
                        ("General", "Mode") => {
                            mode = Some(value.parse::<u8>().map_err(|_| {
                                diag(
                                    DiagnosticCode::MalformedValue,
                                    "invalid Mode",
                                    line_no,
                                    key_column(line, key),
                                )
                            })?)
                        }
                        ("Difficulty", "CircleSize") => {
                            chart.keys = value.parse::<u8>().map_err(|_| {
                                diag(
                                    DiagnosticCode::MalformedValue,
                                    "invalid CircleSize",
                                    line_no,
                                    key_column(line, key),
                                )
                            })?
                        }
                        ("Metadata", "Title") => chart.metadata.title = value.into(),
                        ("Metadata", "Artist") => chart.metadata.artist = value.into(),
                        ("Metadata", "Creator") => chart.metadata.creator = value.into(),
                        ("Metadata", "Version") => chart.metadata.version = value.into(),
                        ("Metadata", "Source") => chart.metadata.source = value.into(),
                        _ => unreachable!(),
                    }
                }
                "TimingPoints" => {
                    if timing_order.saturating_add(object_order) >= limits.max_events {
                        return Err(diag(
                            DiagnosticCode::EventLimit,
                            "event count exceeds configured limit",
                            line_no,
                            1,
                        ));
                    }
                    let p: Vec<_> = line.split(',').map(str::trim).collect();
                    if p.len() < 2 {
                        return Err(diag(
                            DiagnosticCode::MalformedValue,
                            "timing point needs time and beat length",
                            line_no,
                            1,
                        ));
                    }
                    let t = p[0]
                        .parse::<f64>()
                        .ok()
                        .filter(|x| x.is_finite())
                        .ok_or_else(|| {
                            diag(
                                DiagnosticCode::MalformedValue,
                                "invalid timing time",
                                line_no,
                                1,
                            )
                        })?;
                    let b = p[1]
                        .parse::<f64>()
                        .ok()
                        .filter(|x| x.is_finite() && *x != 0.0)
                        .ok_or_else(|| {
                            diag(
                                DiagnosticCode::MalformedValue,
                                "beat length must be finite and nonzero",
                                line_no,
                                p[0].len() + 2,
                            )
                        })?;
                    let inherited = match p.get(6).copied() {
                        Some("0") => false,
                        Some("1") => true,
                        Some(_) => {
                            return Err(diag(
                                DiagnosticCode::MalformedValue,
                                "uninherited flag must be 0 or 1",
                                line_no,
                                1,
                            ))
                        }
                        None => true,
                    };
                    timing_rows.push((
                        t,
                        timing_order,
                        TimingPoint {
                            time: t,
                            beat_length: b,
                            uninherited: inherited,
                        },
                    ));
                    timing_order += 1;
                }
                "HitObjects" => {
                    if timing_order.saturating_add(object_order) >= limits.max_events {
                        return Err(diag(
                            DiagnosticCode::EventLimit,
                            "event count exceeds configured limit",
                            line_no,
                            1,
                        ));
                    }
                    let p: Vec<_> = line.split(',').map(str::trim).collect();
                    if p.len() < 5 {
                        return Err(diag(
                            DiagnosticCode::MalformedValue,
                            "hit object needs five fields",
                            line_no,
                            1,
                        ));
                    }
                    let x = p[0]
                        .parse::<f64>()
                        .ok()
                        .filter(|x| x.is_finite() && (0.0..512.0).contains(x))
                        .ok_or_else(|| {
                            diag(
                                DiagnosticCode::MalformedValue,
                                "x must be finite and in [0, 512)",
                                line_no,
                                1,
                            )
                        })?;
                    let time = p[2].parse::<i64>().map_err(|_| {
                        diag(
                            DiagnosticCode::MalformedValue,
                            "invalid hit time",
                            line_no,
                            1,
                        )
                    })?;
                    let ty = p[3].parse::<u16>().map_err(|_| {
                        diag(
                            DiagnosticCode::MalformedValue,
                            "invalid hit type",
                            line_no,
                            1,
                        )
                    })?;
                    let is_hold = ty & 128 != 0;
                    if ty & !(1 | 2 | 4 | 8 | 128) != 0 {
                        return Err(diag(
                            DiagnosticCode::UnsupportedObject,
                            "unsupported hit object type bits",
                            line_no,
                            1,
                        ));
                    }
                    if ty & (2 | 8) != 0 {
                        return Err(diag(
                            DiagnosticCode::UnsupportedObject,
                            "sliders and spinners are unsupported in mania input",
                            line_no,
                            1,
                        ));
                    }
                    if ty & 1 == 0 && !is_hold {
                        return Err(diag(
                            DiagnosticCode::UnsupportedObject,
                            "unsupported non-note object",
                            line_no,
                            1,
                        ));
                    }
                    let end = if is_hold {
                        let field = p.get(5).ok_or_else(|| {
                            diag(
                                DiagnosticCode::MalformedValue,
                                "hold object needs an end time",
                                line_no,
                                1,
                            )
                        })?;
                        field
                            .split(':')
                            .next()
                            .unwrap_or("")
                            .parse::<i64>()
                            .map_err(|_| {
                                diag(
                                    DiagnosticCode::MalformedValue,
                                    "invalid hold end",
                                    line_no,
                                    1,
                                )
                            })?
                    } else {
                        time
                    };
                    if end < time {
                        return Err(diag(
                            DiagnosticCode::InvalidRelationship,
                            "hold end precedes hit time",
                            line_no,
                            1,
                        ));
                    }
                    let keys = chart.keys;
                    let column =
                        ((x * f64::from(keys) / 512.0).floor() as u8).min(keys.saturating_sub(1));
                    object_rows.push((
                        time,
                        object_order,
                        HitObject {
                            time,
                            end_time: end,
                            column,
                            is_hold,
                        },
                    ));
                    object_order += 1;
                }
                _ => {}
            }
            Ok(())
        })();
        if let Err(error) = result {
            diagnostics.push(error);
        }
    }
    if diagnostics.len() >= limits.max_diagnostics {
        diagnostics.truncate(limits.max_diagnostics);
        if limits.max_diagnostics > 0 {
            diagnostics[limits.max_diagnostics - 1] = diag(
                DiagnosticCode::DiagnosticLimit,
                "diagnostic count exceeds configured limit",
                1,
                1,
            );
        }
    }
    if !saw_version && diagnostics.len() < limits.max_diagnostics {
        diagnostics.push(diag(
            DiagnosticCode::MissingRequired,
            "missing osu file format version",
            1,
            1,
        ));
    }
    match mode {
        Some(3) => {}
        Some(m) => {
            if diagnostics.len() < limits.max_diagnostics {
                diagnostics.push(diag(
                    DiagnosticCode::UnsupportedMode,
                    format!("unsupported beatmap mode {m}; expected osu!mania Mode: 3"),
                    1,
                    1,
                ));
            }
        }
        None => {
            if diagnostics.len() < limits.max_diagnostics {
                diagnostics.push(diag(
                    DiagnosticCode::MissingRequired,
                    "missing General Mode field",
                    1,
                    1,
                ));
            }
        }
    }
    if !(1..=18).contains(&chart.keys) && diagnostics.len() < limits.max_diagnostics {
        diagnostics.push(diag(
            DiagnosticCode::MissingRequired,
            "CircleSize must be between 1 and 18",
            1,
            1,
        ));
    }
    if diagnostics.iter().any(|d| {
        matches!(
            d.code,
            DiagnosticCode::UnsupportedMode | DiagnosticCode::MissingRequired
        )
    }) {
        return ParseReport {
            schema_version: 1,
            chart: None,
            diagnostics,
        };
    }
    timing_rows.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
    object_rows.sort_by_key(|a| (a.0, a.1));
    chart.timing_points = timing_rows.into_iter().map(|r| r.2).collect();
    chart.hit_objects = object_rows.into_iter().map(|r| r.2).collect();
    chart.warnings = diagnostics
        .iter()
        .map(|d| {
            format!(
                "line {}:{}: {}",
                d.location.line, d.location.column, d.message
            )
        })
        .collect();
    ParseReport {
        schema_version: 1,
        chart: Some(chart),
        diagnostics,
    }
}
fn key_column(line: &str, key: &str) -> usize {
    line.find(key).unwrap_or(0) + 1
}
fn diag(
    code: DiagnosticCode,
    message: impl Into<String>,
    line: usize,
    column: usize,
) -> Diagnostic {
    Diagnostic {
        severity: match code {
            DiagnosticCode::MalformedValue
            | DiagnosticCode::DuplicateField
            | DiagnosticCode::UnsupportedObject
            | DiagnosticCode::InvalidRelationship => Severity::Warning,
            _ => Severity::Error,
        },
        code,
        message: message.into(),
        location: SourceLocation { line, column },
    }
}

pub fn serialize(chart: &Chart) -> String {
    let mut s=format!("osu file format v{}\n\n[General]\nMode: 3\n\n[Metadata]\nTitle:{}\nArtist:{}\nCreator:{}\nVersion:{}\nSource:{}\n\n[Difficulty]\nCircleSize:{}\n\n[TimingPoints]\n",chart.version,chart.metadata.title,chart.metadata.artist,chart.metadata.creator,chart.metadata.version,chart.metadata.source,chart.keys);
    for t in &chart.timing_points {
        s.push_str(&format!(
            "{},{},4,2,0,100,{},0\n",
            t.time,
            t.beat_length,
            if t.uninherited { 1 } else { 0 }
        ));
    }
    s.push_str("\n[HitObjects]\n");
    for o in &chart.hit_objects {
        let ty = if o.is_hold { 128 } else { 1 };
        let tail = if o.is_hold {
            format!(",{}:0:0:0:0:", o.end_time)
        } else {
            String::new()
        };
        s.push_str(&format!(
            "{},{},{},{},0{}\n",
            (f64::from(o.column) + 0.5) * 512.0 / f64::from(chart.keys),
            192,
            o.time,
            ty,
            tail
        ));
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;
    const GOOD: &str = "osu file format v14\n[General]\nMode: 3\n[Metadata]\nTitle: T: X\n[Difficulty]\nCircleSize:4\n[TimingPoints]\n0,500,4,2,0,100,1,0\n1000,-50,4,2,0,100,0,0\n[HitObjects]\n64,192,100,1,0\n192,192,200,128,0,900:0:0:0:0:";
    #[test]
    fn parses_key_mapping_hold_and_timing() {
        let c = parse(GOOD).unwrap();
        assert_eq!(c.metadata.title, "T: X");
        assert_eq!(c.hit_objects[1].column, 1);
        assert_eq!(c.hit_objects[1].end_time, 900);
        assert_eq!(c.timing_points[0].bpm(), Some(120.));
        assert_eq!(c.timing_points[1].sv(), Some(2.));
    }
    #[test]
    fn timing_point_conversions_preserve_optional_values() {
        for (uninherited, beat_length, expected_bpm, expected_sv) in [
            (true, 500.0, Some(120.0), None),
            (false, -50.0, None, Some(2.0)),
            (false, 500.0, None, None),
            (true, -50.0, None, None),
            (true, 0.0, None, None),
            (false, -0.0, None, None),
            (true, f64::NAN, None, None),
            (false, f64::NAN, None, None),
        ] {
            let point = TimingPoint {
                time: 0.0,
                beat_length,
                uninherited,
            };
            assert_eq!(point.bpm(), expected_bpm, "{point:?}");
            assert_eq!(point.sv(), expected_sv, "{point:?}");
        }
    }
    #[test]
    fn reports_duplicate_malformed_and_bad_hold_with_locations() {
        let r = parse_report(
            &GOOD
                .replace("CircleSize:4", "CircleSize:no\nCircleSize:4")
                .replace("900:0:0:0:0:", "50:0:0:0:0:"),
        );
        assert!(r
            .diagnostics
            .iter()
            .any(|d| d.code == DiagnosticCode::DuplicateField));
        assert!(r
            .diagnostics
            .iter()
            .any(|d| d.code == DiagnosticCode::InvalidRelationship));
        assert!(r.diagnostics.iter().all(|d| d.location.line > 0));
    }
    #[test]
    fn enforces_byte_limit() {
        let r = parse_report(&"x".repeat(MAX_INPUT_BYTES + 1));
        assert_eq!(r.diagnostics[0].code, DiagnosticCode::InputTooLarge);
    }

    #[test]
    fn configurable_limits_bound_lines_events_and_diagnostics() {
        let limits = ParserLimits {
            max_line_bytes: 12,
            max_events: 1,
            max_diagnostics: 2,
            ..ParserLimits::default()
        };
        let input = "osu file format v14\n[General]\nMode: 3\n[Difficulty]\nCircleSize:4\n[HitObjects]\n64,192,100,1,0\n192,192,200,1,0";
        let report = parse_report_with_limits(input, &limits);
        assert!(report.diagnostics.len() <= 2);
        assert!(report
            .diagnostics
            .iter()
            .any(|d| d.code == DiagnosticCode::LineTooLong));

        let streaming_limits = ParserLimits {
            max_events: 1,
            max_diagnostics: 1,
            ..ParserLimits::default()
        };
        let mut parser = StreamingParser::new(streaming_limits);
        let mut events = parser.push(input.as_bytes());
        events.extend(parser.finish());
        assert!(
            events
                .iter()
                .filter(|event| matches!(event, ChartEvent::Note { .. }))
                .count()
                <= 1
        );
        assert!(parser.diagnostics().len() <= 1);
    }

    #[test]
    fn report_json_is_deterministic_and_diagnostics_have_severity() {
        let first = serde_json::to_string(&parse_report(GOOD)).unwrap();
        let second = serde_json::to_string(&parse_report(GOOD)).unwrap();
        assert_eq!(first, second);
        let malformed = parse_report(&GOOD.replace("0,500,4,2,0,100,1,0", "bad timing"));
        assert_eq!(malformed.diagnostics[0].severity, Severity::Warning);
        assert!(malformed.diagnostics[0].location.line > 0);
    }
    #[test]
    fn streaming_events_are_chunk_boundary_independent() {
        let mut reference = None;
        for width in [1, 2, 7, 64] {
            let mut parser = StreamingParser::new(ParserLimits::default());
            let mut events = Vec::new();
            for chunk in GOOD.as_bytes().chunks(width) {
                events.extend(parser.push(chunk));
            }
            events.extend(parser.finish());
            assert!(parser.diagnostics().is_empty());
            let normalized = events
                .into_iter()
                .map(|event| match event {
                    ChartEvent::Timing { point, .. } => format!(
                        "t:{}:{}:{}",
                        point.time, point.beat_length, point.uninherited
                    ),
                    ChartEvent::Note { object, .. } => format!(
                        "n:{}:{}:{}:{}",
                        object.time, object.end_time, object.column, object.is_hold
                    ),
                    ChartEvent::Header {
                        section,
                        key,
                        value,
                        ..
                    } => format!("h:{section}:{key}:{value}"),
                })
                .collect::<Vec<_>>();
            if let Some(expected) = &reference {
                assert_eq!(&normalized, expected);
            } else {
                reference = Some(normalized);
            }
        }
    }
}
