use mania_parser::{parse, serialize, Chart, HitObject, Metadata, TimingPoint};
use serde::{Deserialize, Serialize};
use std::{fmt, str::FromStr};

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Format {
    Osu,
    Json,
}
impl FromStr for Format {
    type Err = ConvertError;
    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value.to_ascii_lowercase().as_str() {
            "osu" | "osu!mania" => Ok(Self::Osu),
            "json" => Ok(Self::Json),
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
        })
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Provenance {
    pub format: Format,
    pub line: Option<usize>,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct CanonicalChart {
    pub version: u8,
    pub keys: u8,
    pub metadata: Metadata,
    pub timing_points: Vec<TimingPoint>,
    pub hit_objects: Vec<HitObject>,
    pub provenance: Vec<Provenance>,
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
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct ConversionReport {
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
            version: chart.version,
            keys: chart.keys,
            metadata: chart.metadata,
            timing_points: chart.timing_points,
            hit_objects: chart.hit_objects,
            provenance,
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
}

pub fn import(input: &str, format: Format) -> Result<ConversionReport, ConvertError> {
    let mut diagnostics = Vec::new();
    let chart = match format {
        Format::Osu => {
            let mut lines = Vec::new();
            let mut section = "";
            for (idx, raw) in input.lines().enumerate() {
                let line = raw.trim();
                if line.starts_with('[') && line.ends_with(']') {
                    section = &line[1..line.len() - 1];
                } else if section == "TimingPoints" && !line.is_empty() && !line.starts_with("//") {
                    lines.push(Some(idx + 1));
                    let fields: Vec<_> = line.split(',').collect();
                    if fields.len() >= 8
                        && (fields[2] != "4"
                            || fields[3] != "2"
                            || fields[4] != "0"
                            || fields[5] != "100"
                            || fields[7] != "0")
                    {
                        diagnostics.push(Diagnostic { field: "timing_point.attributes".into(), message: "meter, sample set, sample index, volume, or effects are not represented".into(), severity: Severity::Warning, line: Some(idx + 1) });
                    }
                } else if section == "HitObjects" && !line.is_empty() && !line.starts_with("//") {
                    lines.push(Some(idx + 1));
                    let fields: Vec<_> = line.split(',').collect();
                    if let Some(kind) = fields.get(3).and_then(|value| value.parse::<u16>().ok()) {
                        if kind & (1 | 128) == 0 {
                            diagnostics.push(Diagnostic {
                                field: "hit_object.type".into(),
                                message:
                                    "slider, spinner, or other non-note object is not represented"
                                        .into(),
                                severity: Severity::Warning,
                                line: Some(idx + 1),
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
                    diagnostics.push(Diagnostic {
                        field: format!("section.{section}"),
                        message: "section is not represented in the canonical chart".into(),
                        severity: Severity::Warning,
                        line: Some(idx + 1),
                    });
                }
            }
            let parsed = parse(input).map_err(|e| ConvertError(e.to_string()))?;
            for warning in &parsed.warnings {
                let (line, msg) = warning.split_once(": ").unwrap_or(("", warning));
                diagnostics.push(Diagnostic {
                    field: "record".into(),
                    message: msg.into(),
                    severity: Severity::Warning,
                    line: line.strip_prefix("line ").and_then(|s| s.parse().ok()),
                });
            }
            CanonicalChart::from_chart(parsed, format, lines)
        }
        Format::Json => {
            let parsed: Chart = serde_json::from_str(input)
                .map_err(|e| ConvertError(format!("invalid chart JSON: {e}")))?;
            let count = parsed.timing_points.len() + parsed.hit_objects.len();
            CanonicalChart::from_chart(parsed, format, vec![None; count])
        }
    };
    Ok(ConversionReport { chart, diagnostics })
}

pub fn export(chart: &CanonicalChart, format: Format) -> Result<String, ConvertError> {
    match format {
        Format::Osu => Ok(serialize(&chart.to_chart())),
        Format::Json => {
            serde_json::to_string_pretty(&chart.to_chart()).map_err(|e| ConvertError(e.to_string()))
        }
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
        let c = import(&osu, Format::Osu).unwrap().chart;
        assert_eq!(a.to_chart(), b.to_chart());
        assert_eq!(b.to_chart(), c.to_chart());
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
}
