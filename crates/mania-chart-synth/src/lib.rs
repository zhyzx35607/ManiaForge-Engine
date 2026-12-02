use mania_parser::{Chart, HitObject, Metadata, TimingPoint};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct DensityBounds {
    pub min: usize,
    pub max: usize,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct DensitySection {
    pub start_beat: u32,
    pub end_beat: u32,
    pub notes_per_beat: DensityBounds,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct Motif {
    pub name: String,
    pub steps: Vec<MotifStep>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct MotifStep {
    pub tick: u16,
    pub chord_size: u8,
    #[serde(default)]
    pub hold_ticks: u16,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct GenerationSpec {
    pub schema_version: u8,
    pub meter_numerator: u8,
    pub meter_denominator: u8,
    pub bpm: f64,
    pub start_ms: i64,
    pub duration_beats: u32,
    pub lanes: u8,
    pub subdivisions_per_beat: u16,
    pub minimum_spacing_ms: u32,
    pub density: Vec<DensitySection>,
    pub motifs: Vec<Motif>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct GenerationRequest {
    pub schema_version: u8,
    pub seed: u64,
    pub spec: GenerationSpec,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Violation {
    pub code: String,
    pub message: String,
    pub object_index: Option<usize>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct BeatDensity {
    pub beat: u32,
    pub notes: usize,
    pub minimum: usize,
    pub maximum: usize,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct MotifProvenance {
    pub motif: String,
    pub beat: u32,
    pub tick: u16,
    pub lanes: Vec<u8>,
    pub hold_ticks: u16,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct ValidationReport {
    pub valid: bool,
    pub violations: Vec<Violation>,
    pub beat_density: Vec<BeatDensity>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct GenerationDiagnostics {
    pub seed: u64,
    pub motif_cycles: u32,
    pub notes: usize,
    pub density_per_beat: f64,
    pub provenance: Vec<MotifProvenance>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct GenerationOutput {
    pub schema_version: u8,
    pub chart: Chart,
    pub diagnostics: GenerationDiagnostics,
    pub validation: ValidationReport,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum GenerationError {
    InvalidSpec(String),
    Infeasible(String),
}

impl std::fmt::Display for GenerationError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::InvalidSpec(message) => write!(f, "invalid specification: {message}"),
            Self::Infeasible(message) => write!(f, "infeasible specification: {message}"),
        }
    }
}
impl std::error::Error for GenerationError {}

impl GenerationSpec {
    pub fn validate(&self) -> Result<(), GenerationError> {
        if self.schema_version != 1 {
            return Err(GenerationError::InvalidSpec(
                "spec schema_version must be 1".into(),
            ));
        }
        if !(1..=18).contains(&self.lanes) {
            return Err(GenerationError::InvalidSpec(
                "lanes must be between 1 and 18".into(),
            ));
        }
        if self.meter_numerator == 0 || !self.meter_denominator.is_power_of_two() {
            return Err(GenerationError::InvalidSpec(
                "meter must have positive numerator and power-of-two denominator".into(),
            ));
        }
        if !self.bpm.is_finite() || !(1.0..=1000.0).contains(&self.bpm) {
            return Err(GenerationError::InvalidSpec(
                "bpm must be finite and between 1 and 1000".into(),
            ));
        }
        if self.duration_beats == 0 || self.subdivisions_per_beat == 0 {
            return Err(GenerationError::InvalidSpec(
                "duration and subdivisions must be positive".into(),
            ));
        }
        if self.minimum_spacing_ms > 0 && self.minimum_spacing_ms as f64 > 60_000.0 / self.bpm {
            return Err(GenerationError::InvalidSpec(
                "minimum spacing cannot exceed one beat".into(),
            ));
        }
        if self.density.is_empty() || self.motifs.is_empty() {
            return Err(GenerationError::InvalidSpec(
                "density sections and motifs are required".into(),
            ));
        }
        let mut next = 0;
        for section in &self.density {
            if section.start_beat != next
                || section.end_beat <= section.start_beat
                || section.end_beat > self.duration_beats
            {
                return Err(GenerationError::InvalidSpec(
                    "density sections must cover the duration contiguously".into(),
                ));
            }
            let bounds = &section.notes_per_beat;
            if bounds.min > bounds.max
                || bounds.max > usize::from(self.lanes) * usize::from(self.subdivisions_per_beat)
            {
                return Err(GenerationError::InvalidSpec(
                    "density bounds exceed grid capacity".into(),
                ));
            }
            next = section.end_beat;
        }
        if next != self.duration_beats {
            return Err(GenerationError::InvalidSpec(
                "density sections must cover the full duration".into(),
            ));
        }
        for motif in &self.motifs {
            if motif.name.trim().is_empty()
                || motif.steps.is_empty()
                || motif.steps.iter().any(|step| {
                    step.tick >= self.subdivisions_per_beat
                        || step.chord_size == 0
                        || step.chord_size > self.lanes
                        || u32::from(step.tick) + u32::from(step.hold_ticks)
                            >= u32::from(self.subdivisions_per_beat) * self.duration_beats
                })
            {
                return Err(GenerationError::InvalidSpec(format!(
                    "motif '{}' has invalid steps",
                    motif.name
                )));
            }
        }
        if self
            .start_ms
            .checked_add((60_000.0 / self.bpm * f64::from(self.duration_beats)).round() as i64)
            .is_none()
        {
            return Err(GenerationError::InvalidSpec(
                "chart duration exceeds timestamp range".into(),
            ));
        }
        Ok(())
    }

    fn bounds_at(&self, beat: u32) -> &DensityBounds {
        &self
            .density
            .iter()
            .find(|s| beat >= s.start_beat && beat < s.end_beat)
            .expect("validated coverage")
            .notes_per_beat
    }
}

pub fn generate(request: &GenerationRequest) -> Result<GenerationOutput, GenerationError> {
    request.spec.validate()?;
    if request.schema_version != 1 {
        return Err(GenerationError::InvalidSpec(
            "request schema_version must be 1".into(),
        ));
    }
    let spec = &request.spec;
    let beat_ms = 60_000.0 / spec.bpm;
    let tick_ms = beat_ms / f64::from(spec.subdivisions_per_beat);
    let mut rng = Rng(request.seed);
    let mut notes = Vec::new();
    let mut provenance = Vec::new();
    let mut lane_load = vec![0usize; usize::from(spec.lanes)];
    let mut occupied = HashSet::new();
    let mut cycles = 0;
    for beat in 0..spec.duration_beats {
        let bounds = spec.bounds_at(beat);
        let mut count = 0;
        let mut attempts = 0;
        while count < bounds.min
            && attempts < spec.subdivisions_per_beat as usize * spec.motifs.len() * 4
        {
            attempts += 1;
            let motif = &spec.motifs[rng.index(spec.motifs.len())];
            cycles += 1;
            for step in &motif.steps {
                if count >= bounds.min {
                    break;
                }
                let time = spec.start_ms.saturating_add(
                    (f64::from(beat) * beat_ms + f64::from(step.tick) * tick_ms).round() as i64,
                );
                let end_time =
                    time.saturating_add((f64::from(step.hold_ticks) * tick_ms).round() as i64);
                let chord = usize::from(step.chord_size);
                if count + chord > bounds.max {
                    continue;
                }
                let mut lanes: Vec<u8> = (0..spec.lanes).collect();
                lanes.sort_by_key(|lane| (lane_load[usize::from(*lane)], rng.next()));
                let chosen: Vec<u8> = lanes
                    .into_iter()
                    .filter(|lane| {
                        !notes.iter().any(|n: &HitObject| {
                            n.column == *lane
                                && intervals_overlap(time, end_time, n.time, n.end_time)
                        }) && !occupied.contains(&(time, *lane))
                    })
                    .take(chord)
                    .collect();
                if chosen.len() != chord
                    || chosen
                        .iter()
                        .any(|lane| violates_spacing(&notes, *lane, time, spec.minimum_spacing_ms))
                {
                    continue;
                }
                for lane in &chosen {
                    occupied.insert((time, *lane));
                    lane_load[usize::from(*lane)] += 1;
                    notes.push(HitObject {
                        time,
                        end_time,
                        column: *lane,
                        is_hold: step.hold_ticks > 0,
                    });
                }
                count += chord;
                provenance.push(MotifProvenance {
                    motif: motif.name.clone(),
                    beat,
                    tick: step.tick,
                    lanes: chosen,
                    hold_ticks: step.hold_ticks,
                });
            }
        }
        if count < bounds.min {
            return Err(GenerationError::Infeasible(format!(
                "motifs cannot satisfy density minimum {} at beat {beat}",
                bounds.min
            )));
        }
    }
    notes.sort_by_key(|n| (n.time, n.column));
    let chart = Chart {
        version: 14,
        keys: spec.lanes,
        metadata: Metadata {
            title: "Synthesized Chart".into(),
            artist: String::new(),
            creator: "ManiaForge".into(),
            version: format!("seed-{}", request.seed),
            source: String::new(),
        },
        timing_points: vec![TimingPoint {
            time: spec.start_ms as f64,
            beat_length: beat_ms,
            uninherited: true,
        }],
        hit_objects: notes,
        warnings: vec![],
    };
    let validation = validate_chart(&chart, spec);
    if !validation.valid {
        return Err(GenerationError::Infeasible(
            "generated chart failed validation".into(),
        ));
    }
    let event_count = chart.hit_objects.len();
    Ok(GenerationOutput {
        schema_version: 1,
        chart,
        diagnostics: GenerationDiagnostics {
            seed: request.seed,
            motif_cycles: cycles,
            notes: event_count,
            density_per_beat: event_count as f64 / f64::from(spec.duration_beats),
            provenance,
        },
        validation,
    })
}

fn intervals_overlap(a0: i64, a1: i64, b0: i64, b1: i64) -> bool {
    a0 <= b1 && b0 <= a1
}
fn violates_spacing(notes: &[HitObject], lane: u8, time: i64, spacing: u32) -> bool {
    spacing > 0
        && notes
            .iter()
            .any(|n| n.column == lane && n.time.abs_diff(time) < u64::from(spacing))
}

pub fn validate_chart(chart: &Chart, spec: &GenerationSpec) -> ValidationReport {
    let mut violations = Vec::new();
    let mut counts = vec![0usize; spec.duration_beats as usize];
    let mut seen = HashSet::new();
    let beat_ms = 60_000.0 / spec.bpm;
    let end_ms = spec
        .start_ms
        .saturating_add((beat_ms * f64::from(spec.duration_beats)).round() as i64);
    for (index, object) in chart.hit_objects.iter().enumerate() {
        let fail = |code: &str, message: &str| Violation {
            code: code.into(),
            message: message.into(),
            object_index: Some(index),
        };
        if object.column >= spec.lanes {
            violations.push(fail(
                "lane_out_of_range",
                "lane is outside configured lane count",
            ));
        }
        if object.time < spec.start_ms || object.time >= end_ms || object.end_time < object.time {
            violations.push(fail(
                "time_out_of_range",
                "object timing is outside chart duration or reversed",
            ));
        }
        if object.is_hold != (object.end_time > object.time) {
            violations.push(fail(
                "hold_mismatch",
                "hold flag must match positive duration",
            ));
        }
        let rel = object.time.saturating_sub(spec.start_ms).max(0) as f64;
        let tick = (rel / (beat_ms / f64::from(spec.subdivisions_per_beat))).round();
        if (rel - tick * beat_ms / f64::from(spec.subdivisions_per_beat)).abs() > 1.0 {
            violations.push(fail(
                "off_grid",
                "object is not on the configured timing grid",
            ));
        }
        if !seen.insert((object.time, object.column)) {
            violations.push(fail(
                "duplicate_lane_time",
                "duplicate lane occupancy at timestamp",
            ));
        }
        if object.time >= spec.start_ms && object.time < end_ms {
            let beat = (rel / beat_ms).floor() as usize;
            counts[beat] += 1;
        }
        if object.end_time > end_ms {
            violations.push(fail(
                "hold_out_of_range",
                "hold extends past chart duration",
            ));
        }
        if violates_spacing(
            &chart.hit_objects[..index],
            object.column,
            object.time,
            spec.minimum_spacing_ms,
        ) {
            violations.push(fail(
                "minimum_spacing",
                "same-lane objects violate minimum spacing",
            ));
        }
        if object.end_time > object.time
            && chart
                .hit_objects
                .iter()
                .enumerate()
                .any(|(other_i, other)| {
                    other_i != index
                        && other.column == object.column
                        && intervals_overlap(
                            object.time,
                            object.end_time,
                            other.time,
                            other.end_time,
                        )
                })
        {
            violations.push(fail(
                "hold_lane_overlap",
                "objects overlap in the same lane",
            ));
        }
    }
    let beat_density = counts
        .iter()
        .enumerate()
        .map(|(beat, notes)| {
            let bounds = spec.bounds_at(beat as u32);
            if *notes < bounds.min || *notes > bounds.max {
                violations.push(Violation {
                    code: "density_out_of_bounds".into(),
                    message: format!(
                        "beat {beat} has {notes} notes; expected {}..={}",
                        bounds.min, bounds.max
                    ),
                    object_index: None,
                });
            }
            BeatDensity {
                beat: beat as u32,
                notes: *notes,
                minimum: bounds.min,
                maximum: bounds.max,
            }
        })
        .collect();
    ValidationReport {
        valid: violations.is_empty(),
        violations,
        beat_density,
    }
}

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e3779b97f4a7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d049bb133111eb);
        z ^ (z >> 31)
    }
    fn index(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn request() -> GenerationRequest {
        GenerationRequest {
            schema_version: 1,
            seed: 73,
            spec: GenerationSpec {
                schema_version: 1,
                meter_numerator: 4,
                meter_denominator: 4,
                bpm: 120.0,
                start_ms: 0,
                duration_beats: 4,
                lanes: 4,
                subdivisions_per_beat: 4,
                minimum_spacing_ms: 0,
                density: vec![
                    DensitySection {
                        start_beat: 0,
                        end_beat: 2,
                        notes_per_beat: DensityBounds { min: 1, max: 2 },
                    },
                    DensitySection {
                        start_beat: 2,
                        end_beat: 4,
                        notes_per_beat: DensityBounds { min: 2, max: 3 },
                    },
                ],
                motifs: vec![Motif {
                    name: "pulse_hold".into(),
                    steps: vec![
                        MotifStep {
                            tick: 0,
                            chord_size: 1,
                            hold_ticks: 0,
                        },
                        MotifStep {
                            tick: 2,
                            chord_size: 1,
                            hold_ticks: 1,
                        },
                    ],
                }],
            },
        }
    }
    #[test]
    fn seeded_chart_is_deterministic_valid_and_parser_compatible() {
        let request = request();
        let a = generate(&request).unwrap();
        let b = generate(&request).unwrap();
        let a_bytes = serde_json::to_vec(&a).unwrap();
        let b_bytes = serde_json::to_vec(&b).unwrap();
        assert_eq!(a_bytes, b_bytes);
        assert!(a.validation.valid);
        assert!(a
            .chart
            .hit_objects
            .iter()
            .all(|o| o.column < request.spec.lanes));
        let parsed = mania_parser::parse(&mania_parser::serialize(&a.chart)).unwrap();
        assert_eq!(parsed.hit_objects, a.chart.hit_objects);
    }
    #[test]
    fn validator_reports_density_and_lane_conflicts() {
        let request = request();
        let mut chart = generate(&request).unwrap().chart;
        chart.hit_objects.push(HitObject {
            time: 0,
            end_time: 0,
            column: 0,
            is_hold: false,
        });
        let report = validate_chart(&chart, &request.spec);
        assert!(!report.valid);
        assert!(report
            .violations
            .iter()
            .any(|v| v.code == "duplicate_lane_time"));
    }
}
