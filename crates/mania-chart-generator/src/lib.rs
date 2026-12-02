use mania_parser::{Chart, HitObject, Metadata, TimingPoint};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct DensityConstraint {
    pub min: usize,
    pub max: usize,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct Motif {
    pub name: String,
    pub steps: Vec<MotifStep>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct MotifStep {
    pub subdivision_tick: u16,
    pub chord_size: u8,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct GenerationSpec {
    pub schema_version: u8,
    pub key_count: u8,
    pub bpm: f64,
    pub start_ms: i64,
    pub duration_beats: u32,
    pub subdivisions_per_beat: u16,
    pub max_chord_size: u8,
    pub density_per_beat: DensityConstraint,
    pub motifs: Vec<Motif>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct GenerationRequest {
    pub schema_version: u8,
    pub seed: u64,
    pub spec: GenerationSpec,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct GenerationSummary {
    pub schema_version: u8,
    pub seed: u64,
    pub motif_cycles: u32,
    pub event_count: usize,
    pub density_per_beat: f64,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct GenerationOutput {
    pub schema_version: u8,
    pub chart: Chart,
    pub summary: GenerationSummary,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum GenerationError {
    InvalidSpec(String),
    Infeasible(String),
    InvalidChart(String),
}

impl std::fmt::Display for GenerationError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::InvalidSpec(message) => write!(f, "invalid specification: {message}"),
            Self::Infeasible(message) => write!(f, "infeasible specification: {message}"),
            Self::InvalidChart(message) => write!(f, "invalid generated chart: {message}"),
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
        if !(1..=18).contains(&self.key_count) {
            return Err(GenerationError::InvalidSpec(
                "key_count must be between 1 and 18".into(),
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
        if self.max_chord_size == 0 || self.max_chord_size > self.key_count {
            return Err(GenerationError::InvalidSpec(
                "max_chord_size must fit the key count".into(),
            ));
        }
        if self.density_per_beat.min > self.density_per_beat.max
            || self.density_per_beat.max
                > usize::from(self.key_count) * usize::from(self.subdivisions_per_beat)
        {
            return Err(GenerationError::InvalidSpec(
                "per-beat density bounds are inconsistent or exceed grid capacity".into(),
            ));
        }
        if self.motifs.is_empty() || self.motifs.iter().any(|m| m.steps.is_empty()) {
            return Err(GenerationError::InvalidSpec(
                "at least one non-empty motif is required".into(),
            ));
        }
        for motif in &self.motifs {
            if motif.steps.iter().any(|step| {
                step.subdivision_tick >= self.subdivisions_per_beat
                    || step.chord_size == 0
                    || step.chord_size > self.max_chord_size
            }) {
                return Err(GenerationError::InvalidSpec(format!(
                    "motif '{}' has a tick or chord outside configured bounds",
                    motif.name
                )));
            }
        }
        let beat_ms = 60_000.0 / self.bpm;
        if !beat_ms.is_finite() || beat_ms * f64::from(self.duration_beats) > i64::MAX as f64 {
            return Err(GenerationError::InvalidSpec(
                "chart duration exceeds timestamp range".into(),
            ));
        }
        Ok(())
    }
}

pub fn generate(request: &GenerationRequest) -> Result<GenerationOutput, GenerationError> {
    request.spec.validate()?;
    let spec = &request.spec;
    let beat_ms = 60_000.0 / spec.bpm;
    let tick_ms = beat_ms / f64::from(spec.subdivisions_per_beat);
    let mut rng = Rng(request.seed);
    let mut events = Vec::new();
    let mut loads = vec![0usize; usize::from(spec.key_count)];
    let mut lane_at_time = HashSet::new();
    let mut beat_counts = vec![0usize; spec.duration_beats as usize];
    let mut motif_cycles = 0;

    while beat_counts
        .iter()
        .any(|&count| count < spec.density_per_beat.min)
    {
        let motif = &spec.motifs[rng.index(spec.motifs.len())];
        motif_cycles += 1;
        let mut placed_in_cycle = false;
        for beat in 0..spec.duration_beats {
            if beat_counts[beat as usize] >= spec.density_per_beat.max {
                continue;
            }
            for step in &motif.steps {
                if beat_counts[beat as usize] >= spec.density_per_beat.max {
                    break;
                }
                let time = spec.start_ms.saturating_add(
                    (f64::from(beat) * beat_ms + f64::from(step.subdivision_tick) * tick_ms).round()
                        as i64,
                );
                let chord = usize::from(step.chord_size);
                if beat_counts[beat as usize] + chord > spec.density_per_beat.max {
                    continue;
                }
                let mut lanes = (0..spec.key_count).collect::<Vec<_>>();
                lanes.sort_by_key(|lane| (loads[usize::from(*lane)], rng.next()));
                let chosen = lanes.into_iter().take(chord).collect::<Vec<_>>();
                if chosen
                    .iter()
                    .any(|lane| lane_at_time.contains(&(time, *lane)))
                {
                    continue;
                }
                for lane in chosen {
                    lane_at_time.insert((time, lane));
                    loads[usize::from(lane)] += 1;
                    events.push(HitObject {
                        time,
                        end_time: time,
                        column: lane,
                        is_hold: false,
                    });
                }
                beat_counts[beat as usize] += chord;
                placed_in_cycle = true;
            }
        }
        if !placed_in_cycle {
            return Err(GenerationError::Infeasible(format!(
                "motifs cannot satisfy minimum density {} in every beat; blocked at beat {}",
                spec.density_per_beat.min,
                beat_counts
                    .iter()
                    .position(|count| *count < spec.density_per_beat.min)
                    .unwrap_or(0)
            )));
        }
        if motif_cycles
            > spec
                .duration_beats
                .saturating_mul(spec.density_per_beat.min.max(1).min(u32::MAX as usize) as u32)
                .saturating_mul(4)
        {
            return Err(GenerationError::Infeasible(
                "motif expansion exceeded bounded search budget".into(),
            ));
        }
    }
    events.sort_by_key(|event| (event.time, event.column));
    let chart = Chart {
        version: 14,
        keys: spec.key_count,
        metadata: Metadata {
            title: "Generated Chart".into(),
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
        hit_objects: events,
        warnings: Vec::new(),
    };
    validate_chart(&chart, spec)?;
    let event_count = chart.hit_objects.len();
    Ok(GenerationOutput {
        schema_version: 1,
        chart,
        summary: GenerationSummary {
            schema_version: 1,
            seed: request.seed,
            motif_cycles,
            event_count,
            density_per_beat: event_count as f64 / f64::from(spec.duration_beats),
        },
    })
}

pub fn validate_chart(chart: &Chart, spec: &GenerationSpec) -> Result<(), GenerationError> {
    if chart.keys != spec.key_count {
        return Err(GenerationError::InvalidChart(
            "chart key count differs from specification".into(),
        ));
    }
    let end_ms = spec
        .start_ms
        .saturating_add((60_000.0 / spec.bpm * f64::from(spec.duration_beats)).round() as i64);
    let mut seen = HashSet::new();
    let mut counts = vec![0usize; spec.duration_beats as usize];
    let mut previous = None;
    for event in &chart.hit_objects {
        if event.column >= chart.keys {
            return Err(GenerationError::InvalidChart(format!(
                "lane {} is outside key count",
                event.column
            )));
        }
        if event.time < spec.start_ms || event.time >= end_ms || event.end_time < event.time {
            return Err(GenerationError::InvalidChart(
                "event timing is outside chart bounds or reversed".into(),
            ));
        }
        if let Some(last) = previous {
            if event.time < last {
                return Err(GenerationError::InvalidChart(
                    "events are not ordered by time".into(),
                ));
            }
        }
        previous = Some(event.time);
        if !seen.insert((event.time, event.column)) {
            return Err(GenerationError::InvalidChart(
                "duplicate event in the same lane and time".into(),
            ));
        }
        let beat = ((event.time - spec.start_ms) as f64 / (60_000.0 / spec.bpm)).floor() as usize;
        counts[beat] += 1;
        if counts[beat] > spec.density_per_beat.max {
            return Err(GenerationError::InvalidChart(
                "per-beat note-density maximum exceeded".into(),
            ));
        }
    }
    if counts
        .iter()
        .any(|count| *count < spec.density_per_beat.min)
    {
        return Err(GenerationError::InvalidChart(
            "per-beat note-density minimum not met".into(),
        ));
    }
    let mut by_time = std::collections::HashMap::<i64, usize>::new();
    for event in &chart.hit_objects {
        let count = by_time.entry(event.time).or_default();
        *count += 1;
        if *count > usize::from(spec.max_chord_size) {
            return Err(GenerationError::InvalidChart(
                "configured chord limit exceeded".into(),
            ));
        }
    }
    Ok(())
}

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e3779b97f4a7c15);
        let mut value = self.0;
        value = (value ^ (value >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
        value = (value ^ (value >> 27)).wrapping_mul(0x94d049bb133111eb);
        value ^ (value >> 31)
    }
    fn index(&mut self, length: usize) -> usize {
        (self.next() % length as u64) as usize
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn request() -> GenerationRequest {
        GenerationRequest {
            schema_version: 1,
            seed: 8128,
            spec: GenerationSpec {
                schema_version: 1,
                key_count: 4,
                bpm: 120.0,
                start_ms: 0,
                duration_beats: 4,
                subdivisions_per_beat: 4,
                max_chord_size: 2,
                density_per_beat: DensityConstraint { min: 1, max: 3 },
                motifs: vec![Motif {
                    name: "pulse".into(),
                    steps: vec![MotifStep {
                        subdivision_tick: 0,
                        chord_size: 1,
                    }],
                }],
            },
        }
    }

    #[test]
    fn seeded_generation_is_valid_and_canonical() {
        let request = request();
        let first = generate(&request).unwrap();
        let second = generate(&request).unwrap();
        assert_eq!(
            serde_json::to_vec(&first).unwrap(),
            serde_json::to_vec(&second).unwrap()
        );
        validate_chart(&first.chart, &request.spec).unwrap();
        assert_eq!(first.summary.event_count, 4);
    }

    #[test]
    fn reports_unfillable_density() {
        let mut request = request();
        request.spec.density_per_beat.min = 1;
        request.spec.density_per_beat.max = 1;
        request.spec.motifs[0].steps[0].chord_size = 2;
        assert!(matches!(
            generate(&request),
            Err(GenerationError::Infeasible(_))
        ));
    }
}
