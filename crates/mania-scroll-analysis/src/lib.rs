//! Explainable scroll velocity and note-density analysis for osu!mania charts.
//!
//! Timing-point timestamps are normalized to integer microseconds before sorting. This
//! preserves sub-millisecond timing points while making event ordering and boundary
//! comparisons deterministic.

use mania_parser::{Chart, HitObject, TimingPoint};
use serde::{Deserialize, Serialize};
use std::{fmt, io::Read};

const MICROS_PER_MILLI: f64 = 1_000.0;
const MICROS_PER_SECOND: f64 = 1_000_000.0;

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Diagnostic {
    pub code: &'static str,
    pub point_index: Option<usize>,
    pub message: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct AnalysisError(pub Vec<Diagnostic>);
impl fmt::Display for AnalysisError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for (i, diagnostic) in self.0.iter().enumerate() {
            if i > 0 {
                writeln!(f)?;
            }
            write!(f, "{}: {}", diagnostic.code, diagnostic.message)?;
        }
        Ok(())
    }
}
impl std::error::Error for AnalysisError {}

/// Integer microseconds avoid ambiguous equality at timing boundaries.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd, Serialize, Deserialize)]
#[serde(transparent)]
pub struct TimeMicros(pub i64);

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct Region {
    pub start_time_ms: f64,
    pub end_time_ms: Option<f64>,
    pub start_scroll: f64,
    pub end_scroll: Option<f64>,
    /// Scroll units per second, incorporating inherited SV and beat length.
    pub velocity: f64,
    pub beat_length_ms: f64,
    pub inherited_multiplier: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct ObjectAnalysis {
    pub object_index: usize,
    pub time_ms: i64,
    pub end_time_ms: i64,
    pub start_scroll: f64,
    pub end_scroll: f64,
    pub effective_velocity: f64,
    /// Equivalent travel time at the object's onset velocity, in seconds.
    pub effective_travel_time_seconds: f64,
    pub region_index: usize,
    pub is_hold: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct DensityConfig {
    /// Width of each half-open window in milliseconds.
    pub window_ms: u32,
    /// Distance between successive window starts in milliseconds.
    pub step_ms: u32,
}

impl Default for DensityConfig {
    fn default() -> Self {
        Self {
            window_ms: 1_000,
            step_ms: 250,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct DensityWindow {
    pub start_time_ms: i128,
    pub end_time_ms: i128,
    pub tap_count: usize,
    pub hold_count: usize,
    /// Number of distinct timestamps in the window containing two or more note starts.
    pub simultaneous_event_count: usize,
    pub note_count: usize,
    pub notes_per_second: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Analysis {
    pub schema_version: u8,
    pub regions: Vec<Region>,
    pub objects: Vec<ObjectAnalysis>,
    pub density_config: DensityConfig,
    pub density_windows: Vec<DensityWindow>,
    pub diagnostics: Vec<Diagnostic>,
}

#[derive(Clone, Copy, Debug)]
enum EventKind {
    Tempo(f64),
    Inherited(f64),
}

#[derive(Clone, Copy, Debug)]
struct Event {
    time: TimeMicros,
    input_index: usize,
    kind: EventKind,
}

impl Analysis {
    pub fn build(chart: &Chart) -> Result<Self, AnalysisError> {
        Self::build_with_density(chart, DensityConfig::default())
    }

    pub fn build_with_density(
        chart: &Chart,
        density_config: DensityConfig,
    ) -> Result<Self, AnalysisError> {
        let mut errors = Vec::new();
        if density_config.window_ms == 0 || density_config.step_ms == 0 {
            errors.push(diag(
                "invalid-density-config",
                None,
                "Density window and step must both be positive",
            ));
        }

        let mut events = Vec::with_capacity(chart.timing_points.len());
        for (index, point) in chart.timing_points.iter().enumerate() {
            let Some(time) = normalize_time(point.time) else {
                errors.push(diag(
                    "invalid-time",
                    Some(index),
                    "Timing point time must be finite and representable in microseconds",
                ));
                continue;
            };
            let kind = if point.uninherited {
                if !point.beat_length.is_finite() || point.beat_length <= 0.0 {
                    errors.push(diag(
                        "invalid-tempo",
                        Some(index),
                        "Uninherited beat length must be positive and finite",
                    ));
                    continue;
                }
                EventKind::Tempo(point.beat_length)
            } else {
                if !point.beat_length.is_finite() || point.beat_length >= 0.0 {
                    errors.push(diag(
                        "invalid-inherited",
                        Some(index),
                        "Inherited beat length must be negative and finite",
                    ));
                    continue;
                }
                let multiplier = -100.0 / point.beat_length;
                if !multiplier.is_finite() || multiplier <= 0.0 {
                    errors.push(diag(
                        "invalid-velocity",
                        Some(index),
                        "Inherited velocity must be positive and finite",
                    ));
                    continue;
                }
                EventKind::Inherited(multiplier)
            };
            events.push(Event {
                time,
                input_index: index,
                kind,
            });
        }

        events.sort_by_key(|event| (event.time, event.input_index));
        let tempo_events: Vec<_> = events
            .iter()
            .filter(|event| matches!(event.kind, EventKind::Tempo(_)))
            .collect();
        for pair in tempo_events.windows(2) {
            if pair[0].time == pair[1].time {
                errors.push(diag(
                    "ambiguous-tempo-boundary",
                    Some(pair[1].input_index),
                    "Multiple tempo points share a timestamp",
                ));
            }
        }
        let Some(first_tempo) = tempo_events.first().copied() else {
            errors.push(diag(
                "missing-tempo",
                None,
                "At least one valid uninherited timing point is required",
            ));
            return Err(AnalysisError(errors));
        };
        if !errors.is_empty() {
            return Err(AnalysisError(errors));
        }

        let mut beat_length = match first_tempo.kind {
            EventKind::Tempo(value) => value,
            EventKind::Inherited(_) => unreachable!(),
        };
        let mut inherited_multiplier = 1.0;
        for event in events.iter().filter(|event| event.time <= first_tempo.time) {
            match event.kind {
                EventKind::Tempo(value) => beat_length = value,
                EventKind::Inherited(value) => inherited_multiplier = value,
            }
        }

        let mut regions = Vec::new();
        let mut index = events.partition_point(|event| event.time < first_tempo.time);
        let mut previous_time = first_tempo.time;
        let mut previous_velocity = velocity(inherited_multiplier, beat_length);
        let mut scroll = 0.0;
        while index < events.len() {
            let time = events[index].time;
            let elapsed = time.0.checked_sub(previous_time.0).ok_or_else(|| {
                AnalysisError(vec![diag(
                    "time-overflow",
                    None,
                    "Timing interval exceeds representable duration",
                )])
            })?;
            scroll += elapsed as f64 / MICROS_PER_SECOND * previous_velocity;
            let start_scroll = scroll;
            let mut end = index + 1;
            while end < events.len() && events[end].time == time {
                end += 1;
            }
            for event in &events[index..end] {
                match event.kind {
                    EventKind::Tempo(value) => beat_length = value,
                    EventKind::Inherited(value) => inherited_multiplier = value,
                }
            }
            let current_velocity = velocity(inherited_multiplier, beat_length);
            if !start_scroll.is_finite() || !current_velocity.is_finite() || current_velocity <= 0.0
            {
                return Err(AnalysisError(vec![diag(
                    "invalid-effective-velocity",
                    None,
                    "Integrated scroll or effective velocity is not finite",
                )]));
            }
            regions.push(Region {
                start_time_ms: micros_to_millis(time),
                end_time_ms: None,
                start_scroll,
                end_scroll: None,
                velocity: current_velocity,
                beat_length_ms: beat_length,
                inherited_multiplier,
            });
            previous_time = time;
            previous_velocity = current_velocity;
            index = end;
        }

        if regions.is_empty() {
            regions.push(Region {
                start_time_ms: micros_to_millis(first_tempo.time),
                end_time_ms: None,
                start_scroll: 0.0,
                end_scroll: None,
                velocity: previous_velocity,
                beat_length_ms: beat_length,
                inherited_multiplier,
            });
        }
        for idx in 0..regions.len().saturating_sub(1) {
            regions[idx].end_time_ms = Some(regions[idx + 1].start_time_ms);
            regions[idx].end_scroll = Some(regions[idx + 1].start_scroll);
        }

        let mut objects = Vec::with_capacity(chart.hit_objects.len());
        let mut diagnostics = Vec::new();
        for (object_index, object) in chart.hit_objects.iter().enumerate() {
            if object.end_time < object.time {
                diagnostics.push(diag(
                    "invalid-object-range",
                    Some(object_index),
                    "Object end precedes its start; object omitted from scroll metrics",
                ));
                continue;
            }
            if object.end_time.checked_sub(object.time).is_none() {
                diagnostics.push(diag(
                    "object-duration-overflow",
                    Some(object_index),
                    "Object duration exceeds the representable millisecond range",
                ));
                continue;
            }
            let start_scroll = time_to_scroll(&regions, object.time as f64)?;
            let end_scroll = time_to_scroll(&regions, object.end_time as f64)?;
            let region_index = region_at(&regions, object.time as f64);
            let travel_distance = end_scroll - start_scroll;
            let effective_travel_time_seconds = travel_distance / regions[region_index].velocity;
            objects.push(ObjectAnalysis {
                object_index,
                time_ms: object.time,
                end_time_ms: object.end_time,
                start_scroll,
                end_scroll,
                effective_velocity: regions[region_index].velocity,
                effective_travel_time_seconds,
                region_index,
                is_hold: object.is_hold,
            });
            let end_region = region_at(&regions, object.end_time as f64);
            if end_region != region_index {
                diagnostics.push(diag(
                    "object-spans-region",
                    Some(object_index),
                    "Object hold spans one or more timing or velocity region boundaries",
                ));
            }
        }
        diagnostics.sort_by(|a, b| a.point_index.cmp(&b.point_index).then(a.code.cmp(b.code)));
        let density_windows = density_windows(&chart.hit_objects, density_config)?;
        Ok(Self {
            schema_version: 1,
            regions,
            objects,
            density_config,
            density_windows,
            diagnostics,
        })
    }

    pub fn time_to_scroll(&self, time_ms: f64) -> Option<f64> {
        time_to_scroll(&self.regions, time_ms).ok()
    }

    pub fn scroll_to_time(&self, scroll: f64) -> Option<f64> {
        if !scroll.is_finite() {
            return None;
        }
        let index = self
            .regions
            .partition_point(|region| region.start_scroll <= scroll)
            .saturating_sub(1);
        let region = self.regions.get(index)?;
        let time =
            region.start_time_ms + (scroll - region.start_scroll) / region.velocity * 1_000.0;
        time.is_finite().then_some(time)
    }
}

fn velocity(multiplier: f64, beat_length_ms: f64) -> f64 {
    multiplier * 1_000.0 / beat_length_ms
}

fn normalize_time(time_ms: f64) -> Option<TimeMicros> {
    let micros = time_ms * MICROS_PER_MILLI;
    if !micros.is_finite()
        || micros < -9_223_372_036_854_775_808.0
        || micros >= 9_223_372_036_854_775_808.0
    {
        return None;
    }
    Some(TimeMicros(micros.round() as i64))
}

fn micros_to_millis(time: TimeMicros) -> f64 {
    time.0 as f64 / MICROS_PER_MILLI
}

fn region_at(regions: &[Region], time_ms: f64) -> usize {
    regions
        .partition_point(|region| region.start_time_ms <= time_ms)
        .saturating_sub(1)
}

fn time_to_scroll(regions: &[Region], time_ms: f64) -> Result<f64, AnalysisError> {
    if !time_ms.is_finite() {
        return Err(AnalysisError(vec![diag(
            "invalid-object-time",
            None,
            "Object time must be finite",
        )]));
    }
    let index = region_at(regions, time_ms);
    let region = regions.get(index).ok_or_else(|| {
        AnalysisError(vec![diag(
            "missing-region",
            None,
            "No velocity region is available for object time",
        )])
    })?;
    let scroll = region.start_scroll + (time_ms - region.start_time_ms) / 1_000.0 * region.velocity;
    if scroll.is_finite() {
        Ok(scroll)
    } else {
        Err(AnalysisError(vec![diag(
            "scroll-overflow",
            None,
            "Object scroll coordinate is not representable",
        )]))
    }
}

fn density_windows(
    objects: &[HitObject],
    config: DensityConfig,
) -> Result<Vec<DensityWindow>, AnalysisError> {
    if config.window_ms == 0 || config.step_ms == 0 {
        return Ok(Vec::new());
    }
    let mut sorted: Vec<_> = objects
        .iter()
        .filter(|object| object.end_time >= object.time)
        .map(|object| (object.time, object.is_hold))
        .collect();
    sorted.sort_by_key(|(time, _)| *time);
    let (Some((first, _)), Some((last, _))) = (sorted.first(), sorted.last()) else {
        return Ok(Vec::new());
    };
    let window_width = i128::from(config.window_ms);
    let step = i128::from(config.step_ms);
    let mut starts = Vec::new();
    let mut current = i128::from(*first);
    let last = i128::from(*last);
    while current <= last {
        let end = current.checked_add(window_width).ok_or_else(|| {
            AnalysisError(vec![diag(
                "time-overflow",
                None,
                "Density window end overflow",
            )])
        })?;
        starts.push((current, end));
        current = current.checked_add(step).ok_or_else(|| {
            AnalysisError(vec![diag(
                "time-overflow",
                None,
                "Density window step overflow",
            )])
        })?;
    }
    Ok(starts
        .into_iter()
        .map(|(start, end)| {
            let lo = sorted.partition_point(|(time, _)| i128::from(*time) < start);
            let hi = sorted.partition_point(|(time, _)| i128::from(*time) < end);
            let mut taps = 0;
            let mut holds = 0;
            let mut simultaneous = 0;
            let mut index = lo;
            while index < hi {
                let time = sorted[index].0;
                let mut group_end = index + 1;
                while group_end < hi && sorted[group_end].0 == time {
                    group_end += 1;
                }
                simultaneous += usize::from(group_end - index >= 2);
                for (_, is_hold) in &sorted[index..group_end] {
                    if *is_hold {
                        holds += 1;
                    } else {
                        taps += 1;
                    }
                }
                index = group_end;
            }
            let note_count = taps + holds;
            DensityWindow {
                start_time_ms: start,
                end_time_ms: end,
                tap_count: taps,
                hold_count: holds,
                simultaneous_event_count: simultaneous,
                note_count,
                notes_per_second: note_count as f64 * 1_000.0 / config.window_ms as f64,
            }
        })
        .collect())
}

fn diag(code: &'static str, point_index: Option<usize>, message: &str) -> Diagnostic {
    Diagnostic {
        code,
        point_index,
        message: message.into(),
    }
}

pub fn analyze_json(input: &str) -> Result<Analysis, Box<dyn std::error::Error>> {
    let chart: Chart = serde_json::from_str(input)?;
    Ok(Analysis::build(&chart)?)
}

pub fn read_chart<R: Read>(mut reader: R) -> Result<Chart, Box<dyn std::error::Error>> {
    let mut input = String::new();
    reader.read_to_string(&mut input)?;
    Ok(serde_json::from_str(&input)?)
}

pub fn has_timing_points(chart: &Chart) -> bool {
    chart
        .timing_points
        .iter()
        .any(|point: &TimingPoint| point.uninherited)
}

#[cfg(test)]
mod tests {
    use super::*;
    use mania_parser::Metadata;

    fn chart(points: Vec<TimingPoint>, objects: Vec<HitObject>) -> Chart {
        Chart {
            version: 14,
            keys: 4,
            metadata: Metadata::default(),
            timing_points: points,
            hit_objects: objects,
            warnings: vec![],
        }
    }

    fn tempo(time: f64, beat_length: f64) -> TimingPoint {
        TimingPoint {
            time,
            beat_length,
            uninherited: true,
        }
    }

    fn inherited(time: f64, beat_length: f64) -> TimingPoint {
        TimingPoint {
            time,
            beat_length,
            uninherited: false,
        }
    }

    fn note(time: i64, end_time: i64, is_hold: bool) -> HitObject {
        HitObject {
            time,
            end_time,
            column: 0,
            is_hold,
        }
    }

    #[test]
    fn orders_coincident_tempo_and_inherited_events_and_integrates_velocity() {
        let analysis = Analysis::build(&chart(
            vec![
                tempo(0.0, 500.0),
                inherited(1_000.0, -50.0),
                tempo(1_000.0, 250.0),
            ],
            vec![note(500, 1_500, true)],
        ))
        .unwrap();
        assert_eq!(analysis.regions.len(), 2);
        assert_eq!(analysis.regions[1].start_scroll, 2.0);
        assert_eq!(analysis.regions[1].velocity, 8.0);
        assert_eq!(analysis.objects[0].effective_travel_time_seconds, 2.5);
        assert_eq!(analysis.diagnostics[0].code, "object-spans-region");
    }

    #[test]
    fn density_counts_holds_taps_and_boundary_simultaneous_events() {
        let analysis = Analysis::build_with_density(
            &chart(
                vec![tempo(0.0, 500.0)],
                vec![
                    note(0, 5, false),
                    note(0, 500, true),
                    note(1_000, 1_000, false),
                ],
            ),
            DensityConfig {
                window_ms: 1_000,
                step_ms: 1_000,
            },
        )
        .unwrap();
        assert_eq!(analysis.density_windows.len(), 2);
        assert_eq!(analysis.density_windows[0].tap_count, 1);
        assert_eq!(analysis.density_windows[0].hold_count, 1);
        assert_eq!(analysis.density_windows[0].simultaneous_event_count, 1);
        assert_eq!(analysis.density_windows[1].tap_count, 1);
    }

    #[test]
    fn rejects_duplicate_tempo_and_handles_extreme_note_boundaries() {
        let duplicate = Analysis::build(&chart(
            vec![tempo(0.0004, 500.0), tempo(0.00049, 400.0)],
            vec![],
        ))
        .unwrap_err();
        assert!(duplicate
            .0
            .iter()
            .any(|diagnostic| diagnostic.code == "ambiguous-tempo-boundary"));

        let analysis = Analysis::build(&chart(
            vec![tempo(-9_000_000_000_000.0, 500.0)],
            vec![note(i64::MAX, i64::MAX, false)],
        ))
        .unwrap();
        assert!(analysis.objects[0].start_scroll.is_finite());
    }

    #[test]
    fn rejects_time_normalization_and_density_overflow() {
        let error = Analysis::build(&chart(vec![tempo(f64::MAX, 500.0)], vec![])).unwrap_err();
        assert!(error
            .0
            .iter()
            .any(|diagnostic| diagnostic.code == "invalid-time"));

        let chart = chart(
            vec![tempo(0.0, 500.0)],
            vec![note(i64::MAX, i64::MAX, false)],
        );
        let analysis = Analysis::build(&chart).unwrap();
        assert_eq!(
            analysis.density_windows[0].end_time_ms,
            i128::from(i64::MAX) + 1_000
        );
        serde_json::to_vec(&analysis).unwrap();
    }
}
