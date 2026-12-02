use mania_parser::{
    parse_report, serialize, Chart, HitObject, Metadata, TimingPoint, MAX_INPUT_BYTES,
};
use serde::{Deserialize, Serialize};
use std::{fmt, str::FromStr};

/// Conversion outcome for a field or source record.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FieldDisposition {
    Preserved,
    Normalized,
    Lossy,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Format {
    Osu,
    Json,
    Sm,
}
impl FromStr for Format {
    type Err = ConvertError;
    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value.to_ascii_lowercase().as_str() {
            "osu" | "osu!mania" => Ok(Self::Osu),
            "json" => Ok(Self::Json),
            "sm" | "stepmania" => Ok(Self::Sm),
            _ => Err(ConvertError(format!("unsupported format: {value}"))),
        }
    }
}
impl Format {
    pub fn detect(input: &str) -> Result<Self, ConvertError> {
        let s = input.trim_start();
        if s.starts_with("osu file format v") {
            Ok(Self::Osu)
        } else if s.starts_with('{') {
            Ok(Self::Json)
        } else if s.contains("#NOTES:") || s.contains("#TITLE:") {
            Ok(Self::Sm)
        } else {
            Err(ConvertError("cannot detect chart format".into()))
        }
    }
}
impl fmt::Display for Format {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Osu => "osu",
            Self::Json => "json",
            Self::Sm => "sm",
        })
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Provenance {
    pub format: Format,
    pub line: Option<usize>,
}
/// Horizontal osu! playfield span divided into equally sized key lanes.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq)]
pub struct LaneGeometry {
    pub lanes: u8,
    pub min_x: u16,
    pub max_x: u16,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct CanonicalChart {
    /// Version of the canonical interchange schema.
    pub schema_version: u16,
    pub version: u8,
    pub keys: u8,
    pub lane_geometry: LaneGeometry,
    pub metadata: Metadata,
    pub timing_points: Vec<TimingPoint>,
    pub hit_objects: Vec<HitObject>,
    pub provenance: Vec<Provenance>,
    /// Opaque format-specific data retained by the JSON interchange format.
    pub extensions: std::collections::BTreeMap<String, serde_json::Value>,
}

/// Stable interchange schema, deliberately independent of the parser's serde model.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct ChartJson {
    pub schema_version: u16,
    pub version: u8,
    pub keys: u8,
    pub lane_geometry: LaneGeometry,
    pub metadata: Metadata,
    pub timing_points: Vec<TimingPoint>,
    pub hit_objects: Vec<HitObject>,
    #[serde(default)]
    pub extensions: std::collections::BTreeMap<String, serde_json::Value>,
}

impl ChartJson {
    fn from_chart(chart: &CanonicalChart) -> Self {
        Self {
            schema_version: chart.schema_version,
            version: chart.version,
            keys: chart.keys,
            lane_geometry: chart.lane_geometry,
            metadata: chart.metadata.clone(),
            timing_points: chart.timing_points.clone(),
            hit_objects: chart.hit_objects.clone(),
            extensions: chart.extensions.clone(),
        }
    }

    fn into_chart(self, format: Format) -> Result<CanonicalChart, ConvertError> {
        validate_chart_parts(
            self.keys,
            self.lane_geometry,
            &self.timing_points,
            &self.hit_objects,
        )?;
        let mut chart = CanonicalChart::from_chart(
            Chart {
                version: self.version,
                keys: self.keys,
                metadata: self.metadata,
                timing_points: self.timing_points,
                hit_objects: self.hit_objects,
                warnings: Vec::new(),
            },
            format,
            Vec::new(),
        );
        chart.provenance.clear();
        chart.schema_version = self.schema_version;
        chart.extensions = self.extensions;
        if chart.schema_version != 1 {
            return Err(ConvertError(format!(
                "unsupported canonical schema version {}",
                chart.schema_version
            )));
        }
        Ok(chart)
    }
}

fn validate_chart_parts(
    keys: u8,
    geometry: LaneGeometry,
    timing_points: &[TimingPoint],
    hit_objects: &[HitObject],
) -> Result<(), ConvertError> {
    if !(1..=18).contains(&keys) {
        return Err(ConvertError("keys must be between 1 and 18".into()));
    }
    if geometry.lanes != keys || geometry.min_x != 0 || geometry.max_x != 512 {
        return Err(ConvertError(
            "supported lane geometry is the osu! playfield span 0..512 with one lane per key"
                .into(),
        ));
    }
    if timing_points
        .iter()
        .any(|point| !point.time.is_finite() || !point.beat_length.is_finite())
    {
        return Err(ConvertError("timing point values must be finite".into()));
    }
    if hit_objects.iter().any(|object| {
        object.column >= keys
            || object.end_time < object.time
            || (!object.is_hold && object.end_time != object.time)
    }) {
        return Err(ConvertError(
            "hit object has an invalid lane or time range".into(),
        ));
    }
    Ok(())
}

fn import_sm(
    input: &str,
    diagnostics: &mut Vec<Diagnostic>,
) -> Result<CanonicalChart, ConvertError> {
    let mut title = String::new();
    let mut artist = String::new();
    let mut steps_type = String::new();
    let mut meter = 4u8;
    let mut bpms = Vec::<(f64, f64, usize)>::new();
    let mut notes_body: Option<(usize, Vec<String>)> = None;
    let mut in_notes = false;
    let mut notes_fields = Vec::<(usize, String)>::new();
    for (index, raw) in input.lines().enumerate() {
        if raw.len() > 64 * 1024 {
            return Err(ConvertError(format!(
                "StepMania line {} exceeds 65536 byte limit",
                index + 1
            )));
        }
        let line_no = index + 1;
        let line = raw.trim();
        if in_notes {
            if line == ";" {
                if notes_fields.len() >= 6 {
                    steps_type = notes_fields[0].1.clone();
                    meter = notes_fields[3].1.trim().parse().unwrap_or(4);
                    let rows = notes_fields[5..]
                        .iter()
                        .flat_map(|(_, text)| text.lines())
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                        .map(str::to_owned)
                        .collect();
                    notes_body = Some((notes_fields[5].0, rows));
                } else {
                    diagnostics.push(sm_diag("notes", "incomplete #NOTES record", line_no));
                }
                in_notes = false;
                notes_fields.clear();
            } else {
                notes_fields.push((line_no, line.trim_end_matches(':').to_owned()));
            }
            continue;
        }
        if let Some((key, value)) = line.strip_prefix('#').and_then(|s| s.split_once(':')) {
            let value = value.trim_end_matches(';').trim();
            match key.trim().to_ascii_uppercase().as_str() {
                "TITLE" => title = value.to_owned(),
                "ARTIST" => artist = value.to_owned(),
                "BPMS" => {
                    for part in value.split(',') {
                        if let Some((beat, bpm)) = part.split_once('=') {
                            match (beat.trim().parse::<f64>(), bpm.trim().parse::<f64>()) {
                                (Ok(beat), Ok(bpm))
                                    if beat.is_finite() && bpm.is_finite() && bpm > 0.0 =>
                                {
                                    bpms.push((beat, bpm, line_no))
                                }
                                _ => diagnostics.push(sm_diag(
                                    "timing.bpms",
                                    "invalid BPM entry",
                                    line_no,
                                )),
                            }
                        } else {
                            diagnostics.push(sm_diag("timing.bpms", "expected beat=BPM", line_no));
                        }
                    }
                }
                "NOTES" => {
                    in_notes = true;
                    notes_fields.clear();
                }
                _ if !value.is_empty() => diagnostics.push(sm_diag(
                    &format!("tag.{}", key.trim()),
                    "tag is not represented",
                    line_no,
                )),
                _ => {}
            }
        }
    }
    if in_notes {
        diagnostics.push(sm_diag(
            "notes",
            "unterminated #NOTES record",
            input.lines().count(),
        ));
    }
    if bpms.is_empty() {
        return Err(ConvertError(
            "StepMania chart requires a valid #BPMS tag".into(),
        ));
    }
    bpms.sort_by(|a, b| a.0.total_cmp(&b.0));
    let (base_beat, base_bpm, _) = bpms[0];
    if bpms.len() > 1 {
        for (_, _, line) in bpms.iter().skip(1) {
            diagnostics.push(sm_diag("timing.bpms", "BPM change is retained only as a diagnostic; canonical timing points cannot represent beat-position tempo changes", *line));
        }
    }
    let (body_line, rows) = notes_body
        .ok_or_else(|| ConvertError("StepMania chart requires a #NOTES record".into()))?;
    if rows.len() > 1_000_000 {
        return Err(ConvertError(
            "StepMania note row count exceeds 1000000".into(),
        ));
    }
    if !steps_type.to_ascii_lowercase().contains("dance-single") {
        diagnostics.push(sm_diag(
            "notes.steps_type",
            "only dance-single charts are mapped to lanes",
            body_line.saturating_sub(5),
        ));
    }
    if !(1..=18).contains(&meter) {
        return Err(ConvertError(
            "StepMania meter must be between 1 and 18".into(),
        ));
    }
    let keys = meter;
    let mut objects = Vec::new();
    let mut active = std::collections::HashMap::<u8, i64>::new();
    let mut positioned_rows = Vec::new();
    let mut measure = Vec::<(usize, String)>::new();
    let mut measure_number = 0usize;
    for (offset, row) in rows.iter().enumerate() {
        if row == "," {
            let count = measure.len().max(1) as f64;
            let measure_start = measure_number as f64 * 4.0;
            for (index, entry) in measure.drain(..).enumerate() {
                positioned_rows.push((entry.0, entry.1, measure_start));
                let last = positioned_rows.last_mut().unwrap();
                last.2 = measure_start + index as f64 * (4.0 / count);
            }
            measure_number += 1;
        } else {
            measure.push((offset, row.clone()));
        }
    }
    let count = measure.len().max(1) as f64;
    let start_beat = measure_number as f64 * 4.0;
    for (index, entry) in measure.drain(..).enumerate() {
        positioned_rows.push((entry.0, entry.1, start_beat + index as f64 * (4.0 / count)));
    }
    for (offset, row, beat) in positioned_rows {
        if row.len() != 4 || !row.bytes().all(|b| b.is_ascii_digit()) {
            diagnostics.push(sm_diag(
                "notes.row",
                "expected a four-column dance-single row; malformed or unsupported row skipped",
                body_line + offset,
            ));
            continue;
        }
        let mut time_ms = 0.0;
        let mut previous_beat = base_beat;
        let mut tempo = base_bpm;
        for (change_beat, change_bpm, _) in bpms.iter().skip(1).filter(|(b, _, _)| *b <= beat) {
            time_ms += (*change_beat - previous_beat).max(0.0) * 60000.0 / tempo;
            previous_beat = *change_beat;
            tempo = *change_bpm;
        }
        time_ms += (beat - previous_beat).max(0.0) * 60000.0 / tempo;
        let time = time_ms.round() as i64;
        for (lane, cell) in row.bytes().enumerate() {
            let lane = lane as u8;
            match cell {
                b'0' => {}
                b'1' => objects.push(HitObject {
                    time,
                    end_time: time,
                    column: lane,
                    is_hold: false,
                }),
                b'2' => {
                    active.insert(lane, time);
                }
                b'3' => {
                    if let Some(start) = active.remove(&lane) {
                        objects.push(HitObject {
                            time: start,
                            end_time: time.max(start),
                            column: lane,
                            is_hold: true,
                        });
                    } else {
                        diagnostics.push(sm_diag(
                            "notes.roll_tail",
                            "hold tail has no matching head",
                            body_line + offset,
                        ));
                    }
                }
                _ => diagnostics.push(sm_diag(
                    "notes.event",
                    "mine, lift, fake, or other note event is not represented",
                    body_line + offset,
                )),
            }
        }
    }
    for (lane, start) in active {
        diagnostics.push(sm_diag(
            "notes.hold",
            &format!("hold on lane {lane} has no tail"),
            body_line,
        ));
        objects.push(HitObject {
            time: start,
            end_time: start,
            column: lane,
            is_hold: true,
        });
    }
    let mut timing_points = vec![TimingPoint {
        time: 0.0,
        beat_length: 60000.0 / base_bpm,
        uninherited: true,
    }];
    if base_beat != 0.0 {
        timing_points[0].time = -((base_beat * 60000.0 / base_bpm).round());
    }
    let mut chart = CanonicalChart::from_chart(
        Chart {
            version: 1,
            keys,
            metadata: Metadata {
                title,
                artist,
                ..Metadata::default()
            },
            timing_points,
            hit_objects: objects,
            warnings: Vec::new(),
        },
        Format::Sm,
        Vec::new(),
    );
    chart.provenance = chart
        .hit_objects
        .iter()
        .enumerate()
        .map(|(index, _)| Provenance {
            format: Format::Sm,
            line: Some(body_line + index),
        })
        .collect();
    Ok(chart)
}

fn sm_diag(field: &str, message: &str, line: usize) -> Diagnostic {
    Diagnostic {
        field: field.into(),
        message: message.into(),
        severity: Severity::Warning,
        line: Some(line),
        disposition: FieldDisposition::Lossy,
    }
}

fn export_sm(chart: &CanonicalChart) -> Result<String, ConvertError> {
    if chart.keys != 4 {
        return Err(ConvertError(
            "StepMania dance-single export currently requires four keys".into(),
        ));
    }
    let bpm = chart
        .timing_points
        .iter()
        .find(|p| p.uninherited)
        .map(|p| 60000.0 / p.beat_length)
        .filter(|v| v.is_finite() && *v > 0.0)
        .ok_or_else(|| {
            ConvertError("StepMania export requires a positive uninherited tempo".into())
        })?;
    let step = 60000.0 / bpm / 4.0;
    let mut events = std::collections::BTreeMap::<i64, [u8; 4]>::new();
    for object in &chart.hit_objects {
        let start = (object.time as f64 / step).round().max(0.0) as i64;
        let row = events.entry(start).or_insert([b'0'; 4]);
        row[object.column as usize] = if object.is_hold { b'2' } else { b'1' };
        if object.is_hold {
            let end = (object.end_time as f64 / step).round().max(0.0) as i64;
            events.entry(end).or_insert([b'0'; 4])[object.column as usize] = b'3';
        }
    }
    if events.is_empty() {
        events.insert(0, *b"0000");
    }
    let max = *events.keys().next_back().unwrap();
    let mut rows = Vec::new();
    for measure_start in (0..=max).step_by(4) {
        for subdivision in 0..4 {
            let i = measure_start + subdivision;
            let row = events.get(&i).copied().unwrap_or(*b"0000");
            rows.push(String::from_utf8_lossy(&row).into_owned());
        }
        if measure_start + 4 <= max {
            rows.push(",".into());
        }
    }
    Ok(format!("#TITLE:{};\n#ARTIST:{};\n#BPMS:0={:.6};\n#NOTES:\n     dance-single:\n     :\n     Hard:\n     {}:\n     0.000,0.000,0.000,0.000,0.000:\n{}\n;\n", chart.metadata.title, chart.metadata.artist, bpm, chart.keys, rows.join("\n")))
}
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq)]
pub struct LossPolicy {
    pub max_severity: Severity,
    pub allow_count: usize,
}
impl Default for LossPolicy {
    fn default() -> Self {
        Self {
            max_severity: Severity::Warning,
            allow_count: usize::MAX,
        }
    }
}
#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Severity {
    Info,
    Warning,
    Error,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Diagnostic {
    pub field: String,
    pub message: String,
    pub severity: Severity,
    pub line: Option<usize>,
    pub disposition: FieldDisposition,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct ConversionReport {
    /// Schema version for the diagnostic envelope, independent of chart version.
    pub report_version: u8,
    pub chart: CanonicalChart,
    pub diagnostics: Vec<Diagnostic>,
}
#[derive(Debug)]
pub struct ConvertError(pub String);
impl fmt::Display for ConvertError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}
impl std::error::Error for ConvertError {}

impl CanonicalChart {
    pub fn from_chart(chart: Chart, format: Format, lines: Vec<Option<usize>>) -> Self {
        let mut provenance =
            Vec::with_capacity(chart.timing_points.len() + chart.hit_objects.len());
        provenance.extend(
            chart
                .timing_points
                .iter()
                .enumerate()
                .map(|(i, _)| Provenance {
                    format,
                    line: lines.get(i).copied().flatten(),
                }),
        );
        provenance.extend(
            chart
                .hit_objects
                .iter()
                .enumerate()
                .map(|(i, _)| Provenance {
                    format,
                    line: lines.get(chart.timing_points.len() + i).copied().flatten(),
                }),
        );
        Self {
            schema_version: 1,
            version: chart.version,
            keys: chart.keys,
            lane_geometry: LaneGeometry {
                lanes: chart.keys,
                min_x: 0,
                max_x: 512,
            },
            metadata: chart.metadata,
            timing_points: chart.timing_points,
            hit_objects: chart.hit_objects,
            provenance,
            extensions: std::collections::BTreeMap::new(),
        }
    }
    pub fn to_chart(&self) -> Chart {
        Chart {
            version: self.version,
            keys: self.keys,
            metadata: self.metadata.clone(),
            timing_points: self.timing_points.clone(),
            hit_objects: self.hit_objects.clone(),
            warnings: Vec::new(),
        }
    }

    /// Sort records into a reproducible order. Timing points at equal timestamps
    /// sort by inheritance, and simultaneous objects sort by lane and duration.
    pub fn normalize(&mut self) {
        self.timing_points.sort_by(|a, b| {
            a.time
                .total_cmp(&b.time)
                .then_with(|| b.uninherited.cmp(&a.uninherited))
        });
        self.hit_objects
            .sort_by_key(|object| (object.time, object.column, object.end_time, object.is_hold));
        self.provenance.clear();
    }
}

pub fn import(input: &str, format: Format) -> Result<ConversionReport, ConvertError> {
    if input.len() > MAX_INPUT_BYTES {
        return Err(ConvertError(format!(
            "input exceeds {MAX_INPUT_BYTES} byte limit"
        )));
    }
    let mut diagnostics = Vec::new();
    let chart = match format {
        Format::Osu => {
            let mut timing_lines = Vec::new();
            let mut object_lines = Vec::new();
            let mut section = "";
            for (idx, raw) in input.lines().enumerate() {
                let line = raw.trim();
                if line.starts_with('[') && line.ends_with(']') {
                    section = &line[1..line.len() - 1];
                } else if section == "TimingPoints" && !line.is_empty() && !line.starts_with("//") {
                    let fields: Vec<_> = line.split(',').collect();
                    let time = fields
                        .first()
                        .and_then(|value| value.trim().parse().ok())
                        .unwrap_or(f64::NAN);
                    timing_lines.push((time, idx + 1));
                    if fields.len() >= 8
                        && (fields[2] != "4"
                            || fields[3] != "2"
                            || fields[4] != "0"
                            || fields[5] != "100"
                            || fields[7] != "0")
                    {
                        diagnostics.push(Diagnostic { field: "timing_point.attributes".into(), message: "meter, sample set, sample index, volume, or effects are not represented".into(), severity: Severity::Warning, line: Some(idx + 1), disposition: FieldDisposition::Lossy });
                    }
                } else if section == "HitObjects" && !line.is_empty() && !line.starts_with("//") {
                    let fields: Vec<_> = line.split(',').collect();
                    let time = fields
                        .get(2)
                        .and_then(|value| value.trim().parse::<i64>().ok())
                        .map_or(f64::NAN, |time| time as f64);
                    object_lines.push((time, idx + 1));
                    if let Some(kind) = fields.get(3).and_then(|value| value.parse::<u16>().ok()) {
                        if kind & (1 | 128) == 0 {
                            diagnostics.push(Diagnostic {
                                field: "hit_object.type".into(),
                                message:
                                    "slider, spinner, or other non-note object is not represented"
                                        .into(),
                                severity: Severity::Warning,
                                line: Some(idx + 1),
                                disposition: FieldDisposition::Lossy,
                            });
                        }
                    }
                }
                if section != "General"
                    && section != "Metadata"
                    && section != "Difficulty"
                    && section != "TimingPoints"
                    && section != "HitObjects"
                    && !section.is_empty()
                {
                    if line.is_empty() || line.starts_with("//") {
                        continue;
                    }
                    diagnostics.push(Diagnostic {
                        field: format!("section.{section}"),
                        message: "section is not represented in the canonical chart".into(),
                        severity: Severity::Warning,
                        line: Some(idx + 1),
                        disposition: FieldDisposition::Lossy,
                    });
                }
                if let Some((key, _)) = line.split_once(':') {
                    let known = match section {
                        "General" => key.trim() == "Mode",
                        "Metadata" => matches!(
                            key.trim(),
                            "Title" | "Artist" | "Creator" | "Version" | "Source"
                        ),
                        "Difficulty" => key.trim() == "CircleSize",
                        _ => true,
                    };
                    if !known {
                        diagnostics.push(Diagnostic {
                            field: format!("{section}.{}", key.trim()),
                            message: "field is outside the supported canonical subset".into(),
                            severity: Severity::Warning,
                            line: Some(idx + 1),
                            disposition: FieldDisposition::Lossy,
                        });
                    }
                }
            }
            let parsed_report = parse_report(input);
            let parsed = parsed_report.chart.ok_or_else(|| {
                ConvertError(parsed_report.diagnostics.first().map_or_else(
                    || "invalid osu!mania chart".to_owned(),
                    |diagnostic| diagnostic.message.clone(),
                ))
            })?;
            let rejected_lines: std::collections::HashSet<_> = parsed_report
                .diagnostics
                .iter()
                .map(|warning| warning.location.line)
                .collect();
            timing_lines.retain(|(_, line)| !rejected_lines.contains(line));
            object_lines.retain(|(_, line)| !rejected_lines.contains(line));
            timing_lines.sort_by(|a, b| a.0.total_cmp(&b.0));
            object_lines.sort_by(|a, b| a.0.total_cmp(&b.0));
            let lines: Vec<_> = timing_lines
                .into_iter()
                .chain(object_lines)
                .map(|(_, line)| Some(line))
                .collect();
            for warning in &parsed_report.diagnostics {
                diagnostics.push(Diagnostic {
                    field: match warning.code {
                        mania_parser::DiagnosticCode::UnsupportedObject => "hit_object.type".into(),
                        mania_parser::DiagnosticCode::MalformedValue
                        | mania_parser::DiagnosticCode::InvalidRelationship
                            if section_at_line(input, warning.location.line) == "HitObjects" =>
                        {
                            "hit_object.lane".into()
                        }
                        mania_parser::DiagnosticCode::MalformedValue
                        | mania_parser::DiagnosticCode::InvalidRelationship => "record".into(),
                        _ => "chart".into(),
                    },
                    message: warning.message.clone(),
                    severity: Severity::Warning,
                    line: Some(warning.location.line),
                    disposition: FieldDisposition::Lossy,
                });
            }
            CanonicalChart::from_chart(parsed, format, lines)
        }
        Format::Json => {
            let parsed: ChartJson = serde_json::from_str(input)
                .map_err(|e| ConvertError(format!("invalid chart JSON: {e}")))?;
            parsed.into_chart(format)?
        }
        Format::Sm => import_sm(input, &mut diagnostics)?,
    };
    if chart.schema_version != 1 {
        return Err(ConvertError(format!(
            "unsupported canonical schema version {}",
            chart.schema_version
        )));
    }
    let mut starts = std::collections::HashMap::<u64, f64>::new();
    if format == Format::Osu {
        for point in &chart.timing_points {
            if point.time.fract() != 0.0 || point.beat_length.fract() != 0.0 {
                diagnostics.push(Diagnostic {
                    field: "timing_point.precision".into(),
                    message: "fractional osu timing values are quantized to integer milliseconds by the supported parser/exporter".into(),
                    severity: Severity::Warning,
                    line: None,
                    disposition: FieldDisposition::Lossy,
                });
            }
        }
    }
    if format == Format::Sm {
        if chart
            .timing_points
            .iter()
            .filter(|point| point.uninherited)
            .count()
            > 1
        {
            diagnostics.push(Diagnostic {
                field: "timing_changes".into(),
                message: "StepMania BPM changes are approximated against the initial tempo".into(),
                severity: Severity::Warning,
                line: None,
                disposition: FieldDisposition::Lossy,
            });
        }
        if !chart.timing_points.is_empty() {
            let step = chart
                .timing_points
                .iter()
                .find(|point| point.uninherited)
                .map(|point| point.beat_length / 4.0)
                .unwrap_or(0.0);
            if step > 0.0
                && chart.hit_objects.iter().any(|object| {
                    ((object.time as f64 / step).round() * step - object.time as f64).abs() > 0.5
                        || (object.is_hold
                            && ((object.end_time as f64 / step).round() * step
                                - object.end_time as f64)
                                .abs()
                                > 0.5)
                })
            {
                diagnostics.push(Diagnostic { field: "notes.timing_precision".into(), message: "event times are quantized to the nearest StepMania sixteenth-note row on export".into(), severity: Severity::Warning, line: None, disposition: FieldDisposition::Lossy });
            }
        }
    }
    for point in chart.timing_points.iter().filter(|point| point.uninherited) {
        let time_key = if point.time == 0.0 {
            0
        } else {
            point.time.to_bits()
        };
        if let Some(previous) = starts.insert(time_key, point.beat_length) {
            if previous.to_bits() != point.beat_length.to_bits() {
                diagnostics.push(Diagnostic {
                    field: "timing_point.ambiguity".into(),
                    message: format!("conflicting uninherited timing points at {} ms", point.time),
                    severity: Severity::Warning,
                    line: None,
                    disposition: FieldDisposition::Lossy,
                });
            }
        }
    }
    Ok(ConversionReport {
        report_version: 1,
        chart,
        diagnostics,
    })
}

fn section_at_line(input: &str, line_number: usize) -> &str {
    let mut section = "";
    for line in input.lines().take(line_number) {
        let line = line.trim();
        if line.starts_with('[') && line.ends_with(']') {
            section = &line[1..line.len() - 1];
        }
    }
    section
}

/// Import and normalize a chart while retaining all import diagnostics.
pub fn normalize(input: &str, format: Format) -> Result<ConversionReport, ConvertError> {
    let mut report = import(input, format)?;
    let before = report.chart.to_chart();
    report.chart.normalize();
    if before.timing_points != report.chart.timing_points
        || before.hit_objects != report.chart.hit_objects
    {
        report.diagnostics.push(Diagnostic {
            field: "normalization.order".into(),
            message: "records were reordered into canonical timestamp and lane order".into(),
            severity: Severity::Info,
            line: None,
            disposition: FieldDisposition::Normalized,
        });
    }
    Ok(report)
}

/// Compare canonical semantics after a requested-format round trip.
pub fn round_trip_diff(input: &str, format: Format) -> Result<RoundTripDiff, ConvertError> {
    let original = normalize(input, format)?;
    let encoded = export(&original.chart, format)?;
    let after = normalize(&encoded, format)?;
    let equal = original.chart.to_chart() == after.chart.to_chart();
    let has_loss = original
        .diagnostics
        .iter()
        .chain(&after.diagnostics)
        .any(|diagnostic| diagnostic.severity >= Severity::Warning);
    Ok(RoundTripDiff {
        classification: if has_loss {
            RoundTripClassification::IrrecoverableLoss
        } else if equal {
            RoundTripClassification::SemanticEquality
        } else {
            RoundTripClassification::RepresentationalDifference
        },
        equal,
        before: original.chart,
        after: after.chart,
        diagnostics: original
            .diagnostics
            .into_iter()
            .chain(after.diagnostics)
            .collect(),
    })
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct RoundTripDiff {
    pub classification: RoundTripClassification,
    pub equal: bool,
    pub before: CanonicalChart,
    pub after: CanonicalChart,
    pub diagnostics: Vec<Diagnostic>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RoundTripClassification {
    SemanticEquality,
    RepresentationalDifference,
    IrrecoverableLoss,
}

pub fn export(chart: &CanonicalChart, format: Format) -> Result<String, ConvertError> {
    validate_chart_parts(
        chart.keys,
        chart.lane_geometry,
        &chart.timing_points,
        &chart.hit_objects,
    )?;
    match format {
        Format::Osu => Ok(serialize(&chart.to_chart())),
        Format::Json => {
            validate_chart_parts(
                chart.keys,
                chart.lane_geometry,
                &chart.timing_points,
                &chart.hit_objects,
            )?;
            serde_json::to_string_pretty(&ChartJson::from_chart(chart))
                .map_err(|e| ConvertError(e.to_string()))
        }
        Format::Sm => export_sm(chart),
    }
}
pub fn convert(
    input: &str,
    from: Format,
    to: Format,
    policy: LossPolicy,
) -> Result<(String, ConversionReport), ConvertError> {
    let report = import(input, from)?;
    let rejected = report
        .diagnostics
        .iter()
        .filter(|d| d.severity > policy.max_severity)
        .count();
    if rejected > policy.allow_count {
        return Err(ConvertError(format!(
            "loss policy rejected conversion: {rejected} diagnostic(s) exceed policy"
        )));
    }
    Ok((export(&report.chart, to)?, report))
}

/// Stable semantic summary suitable for CLI output and scripting.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct ChartSummary {
    pub version: u8,
    pub keys: u8,
    pub title: String,
    pub artist: String,
    pub timing_points: usize,
    pub tap_count: usize,
    pub hold_count: usize,
}

pub fn summarize(chart: &CanonicalChart) -> ChartSummary {
    ChartSummary {
        version: chart.version,
        keys: chart.keys,
        title: chart.metadata.title.clone(),
        artist: chart.metadata.artist.clone(),
        timing_points: chart.timing_points.len(),
        tap_count: chart
            .hit_objects
            .iter()
            .filter(|object| !object.is_hold)
            .count(),
        hold_count: chart
            .hit_objects
            .iter()
            .filter(|object| object.is_hold)
            .count(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn supported_formats_round_trip_semantics_both_directions() {
        let a = import(include_str!("../fixtures/synthetic.osu"), Format::Osu)
            .unwrap()
            .chart;
        let json = export(&a, Format::Json).unwrap();
        let b = import(&json, Format::Json).unwrap().chart;
        let osu = export(&b, Format::Osu).unwrap();
        assert_eq!(osu, include_str!("../fixtures/synthetic.canonical.osu"));
        let c = import(&osu, Format::Osu).unwrap().chart;
        assert_eq!(a.to_chart(), b.to_chart());
        assert_eq!(b.to_chart(), c.to_chart());
    }

    #[test]
    fn checked_in_json_fixture_preserves_normalized_events_and_timing() {
        let source = include_str!("../fixtures/synthetic.osu");
        let original = normalize(source, Format::Osu).unwrap().chart;
        let json = export(&original, Format::Json).unwrap();
        let fixture: ChartJson =
            serde_json::from_str(include_str!("../fixtures/synthetic.json")).unwrap();
        assert_eq!(serde_json::from_str::<ChartJson>(&json).unwrap(), fixture);
        let restored = import(include_str!("../fixtures/synthetic.json"), Format::Json)
            .unwrap()
            .chart;
        let mut expected = original.clone();
        expected.provenance.clear();
        assert_eq!(restored.to_chart(), expected.to_chart());
        assert_eq!(
            export(&restored, Format::Json).unwrap(),
            include_str!("../fixtures/synthetic.json").trim()
        );
    }
    #[test]
    fn strict_policy_rejects_loss_and_provenance_is_available() {
        let source = include_str!("../fixtures/unsupported.osu");
        let r = import(source, Format::Osu).unwrap();
        assert!(r
            .diagnostics
            .iter()
            .any(|d| d.field == "timing_point.attributes"));
        assert!(r.diagnostics.iter().any(|d| d.field == "hit_object.type"));
        assert!(r.chart.provenance.iter().any(|p| p.line.is_some()));
        assert!(convert(
            source,
            Format::Osu,
            Format::Json,
            LossPolicy {
                max_severity: Severity::Info,
                allow_count: 0
            }
        )
        .is_err());
    }

    #[test]
    fn reports_conflicting_timing_and_dropped_objects_as_loss() {
        let source = include_str!("../fixtures/unsupported.osu")
            .replace(
                "0,500,4,2,0,80,1,0",
                "0,500,4,2,0,80,1,0\n0,600,4,2,0,80,1,0",
            )
            .replace(
                "[HitObjects]",
                "[Metadata]\nTitle:Example\nTags:unrepresented\n[HitObjects]",
            );
        let report = import(&source, Format::Osu).unwrap();
        assert!(report
            .diagnostics
            .iter()
            .any(|item| item.field == "timing_point.ambiguity"));
        assert!(report
            .diagnostics
            .iter()
            .any(|item| item.field == "hit_object.type"));
        assert!(report
            .diagnostics
            .iter()
            .any(|item| item.field == "Metadata.Tags"));
        assert_eq!(
            round_trip_diff(&source, Format::Osu)
                .unwrap()
                .classification,
            RoundTripClassification::IrrecoverableLoss
        );
    }

    #[test]
    fn both_encodings_reject_inputs_over_the_bound() {
        let oversized = " ".repeat(MAX_INPUT_BYTES + 1);
        for format in [Format::Osu, Format::Json, Format::Sm] {
            assert!(import(&oversized, format)
                .unwrap_err()
                .to_string()
                .contains("byte limit"));
        }
    }

    #[test]
    fn stepmania_fixture_import_export_and_reports_unsupported_tags() {
        let source = include_str!("../fixtures/synthetic.sm");
        assert_eq!(Format::detect(source).unwrap(), Format::Sm);
        let report = import(source, Format::Sm).unwrap();
        assert_eq!(report.chart.keys, 4);
        assert_eq!(report.chart.metadata.title, "Mini Mania");
        assert_eq!(report.chart.hit_objects.len(), 3);
        assert_eq!(report.chart.hit_objects[1].time, 667);
        assert!(report
            .chart
            .hit_objects
            .iter()
            .any(|object| object.is_hold && object.end_time == 1333));
        assert!(report
            .chart
            .provenance
            .iter()
            .any(|item| item.format == Format::Sm && item.line.is_some()));
        let encoded = export(&report.chart, Format::Sm).unwrap();
        let restored = import(&encoded, Format::Sm).unwrap();
        assert_eq!(
            report.chart.hit_objects.len(),
            restored.chart.hit_objects.len()
        );
        assert!(import(&encoded, Format::Sm).unwrap().chart.hit_objects[1].time > 0);
        let tagged = source.replace("#ARTIST:", "#SUBTITLE:unused;\n#ARTIST:");
        assert!(import(&tagged, Format::Sm)
            .unwrap()
            .diagnostics
            .iter()
            .any(|d| d.field == "tag.SUBTITLE" && d.line.is_some()));
    }

    #[test]
    fn provenance_tracks_records_after_parser_sorting() {
        let source = "osu file format v14\n[General]\nMode:3\n[Difficulty]\nCircleSize:4\n[HitObjects]\n64,192,200,1,0\n192,192,100,1,0\n";
        let chart = import(source, Format::Osu).unwrap().chart;
        assert_eq!(
            chart
                .hit_objects
                .iter()
                .map(|object| object.time)
                .collect::<Vec<_>>(),
            [100, 200]
        );
        assert_eq!(
            chart
                .provenance
                .iter()
                .map(|item| item.line.unwrap())
                .collect::<Vec<_>>(),
            [8, 7]
        );
    }

    #[test]
    fn normalizes_deterministically_and_round_trip_diff_is_equal() {
        let source = include_str!("../fixtures/synthetic.osu");
        let diff = round_trip_diff(source, Format::Osu).unwrap();
        assert!(diff.equal);
        let mut chart = diff.before;
        chart.hit_objects.reverse();
        chart.normalize();
        let objects = chart.hit_objects.clone();
        chart.normalize();
        assert_eq!(objects, chart.hit_objects);
    }

    #[test]
    fn malformed_rows_and_unrepresented_sections_are_reported() {
        let source = "osu file format v14\n[General]\nMode:3\n[Difficulty]\nCircleSize:4\n[HitObjects]\n600,192,100,1,0\n[Events]\n0,0,\"bg.jpg\"";
        let report = import(source, Format::Osu).unwrap();
        assert!(report
            .diagnostics
            .iter()
            .any(|d| d.field == "hit_object.lane"));
        assert!(report
            .diagnostics
            .iter()
            .any(|d| d.field == "section.Events"));
    }

    #[test]
    fn independent_json_schema_round_trips_and_rejects_unknown_fields() {
        let chart = import(include_str!("../fixtures/synthetic.osu"), Format::Osu)
            .unwrap()
            .chart;
        let encoded = export(&chart, Format::Json).unwrap();
        let decoded = import(&encoded, Format::Json).unwrap().chart;
        assert_eq!(chart.to_chart(), decoded.to_chart());
        assert!(!encoded.contains("warnings"));
        let unknown = encoded.replace("\"version\"", "\"warnings\":[],\"version\"");
        assert!(import(&unknown, Format::Json).is_err());
    }

    #[test]
    fn json_adapter_rejects_invalid_lanes_and_non_finite_timing() {
        let valid = export(
            &import(include_str!("../fixtures/synthetic.osu"), Format::Osu)
                .unwrap()
                .chart,
            Format::Json,
        )
        .unwrap();
        let invalid_lane = valid.replace("\"column\": 0", "\"column\": 4");
        assert!(import(&invalid_lane, Format::Json).is_err());
        let non_finite = valid.replace("\"beat_length\": 500.0", "\"beat_length\": 1e999");
        assert!(import(&non_finite, Format::Json).is_err());
    }

    #[test]
    fn normalization_orders_simultaneous_objects_by_lane_and_reports_loss_disposition() {
        let source = "osu file format v14\n[General]\nMode:3\n[Difficulty]\nCircleSize:4\n[HitObjects]\n448,192,200,1,0\n64,192,100,1,0\n128,192,200,1,0";
        let report = normalize(source, Format::Osu).unwrap();
        assert_eq!(
            report
                .chart
                .hit_objects
                .iter()
                .map(|o| o.time)
                .collect::<Vec<_>>(),
            vec![100, 200, 200]
        );
        assert_eq!(report.chart.hit_objects[1].column, 1);
        assert_eq!(report.chart.hit_objects[2].column, 3);
    }

    #[test]
    fn conversion_report_has_version_and_loss_diagnostics_are_stable() {
        let source = include_str!("../fixtures/unsupported.osu");
        let first = import(source, Format::Osu).unwrap();
        let second = import(source, Format::Osu).unwrap();
        assert_eq!(first.report_version, 1);
        assert_eq!(first.diagnostics, second.diagnostics);
        assert!(first.diagnostics.iter().all(|diagnostic| {
            diagnostic.severity >= Severity::Warning
                && diagnostic.disposition == FieldDisposition::Lossy
        }));
    }
}
