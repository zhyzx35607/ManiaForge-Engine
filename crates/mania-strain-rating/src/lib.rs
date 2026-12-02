//! Deterministic, explainable time-window strain estimates for mania charts.
use mania_chart_canonicalizer::{CanonicalChart, LaneEvent};
use mania_parser::Chart;
use serde::{Deserialize, Serialize};
use std::fmt;

pub const REPORT_SCHEMA_VERSION: u32 = 1;
pub const ALGORITHM_VERSION: &str = "maniaforge-windowed-strain-v1";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StrainError(pub String);
impl fmt::Display for StrainError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}
impl std::error::Error for StrainError {}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct StrainConfig {
    pub window_ms: i64,
    pub hand_split: f64,
    pub lane_density_weight: f64,
    pub hand_load_weight: f64,
    pub burst_weight: f64,
    pub hold_weight: f64,
    pub recovery_half_life_ms: f64,
    pub lane_decay_half_life_ms: f64,
    pub density_exponent: f64,
    pub coordination_weight: f64,
    pub star_scale: f64,
}
impl Default for StrainConfig {
    fn default() -> Self {
        Self {
            window_ms: 1000,
            hand_split: 0.5,
            lane_density_weight: 1.0,
            hand_load_weight: 0.8,
            burst_weight: 1.2,
            hold_weight: 0.3,
            recovery_half_life_ms: 750.0,
            lane_decay_half_life_ms: 500.0,
            density_exponent: 1.0,
            coordination_weight: 0.5,
            star_scale: 1.0,
        }
    }
}
impl StrainConfig {
    pub fn validate(&self) -> Result<(), StrainError> {
        if self.window_ms <= 0
            || !self.hand_split.is_finite()
            || !(0.0..=1.0).contains(&self.hand_split)
            || !self.recovery_half_life_ms.is_finite()
            || self.recovery_half_life_ms <= 0.0
            || !self.lane_decay_half_life_ms.is_finite()
            || self.lane_decay_half_life_ms <= 0.0
            || !self.density_exponent.is_finite()
            || self.density_exponent <= 0.0
            || !self.star_scale.is_finite()
            || self.star_scale <= 0.0
            || [
                self.lane_density_weight,
                self.hand_load_weight,
                self.burst_weight,
                self.hold_weight,
                self.coordination_weight,
            ]
            .iter()
            .any(|v| !v.is_finite() || *v < 0.0)
        {
            return Err(StrainError("invalid strain configuration".into()));
        }
        Ok(())
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct StrainEvent {
    pub time_ms: i64,
    pub end_ms: i64,
    pub lane: u8,
}
/// Converts a parsed chart to sorted scoring events. Invalid lanes, negative times, reversed
/// holds, duplicate same-lane starts, and holds that overlap in a lane are rejected.
pub fn events_from_chart(chart: &Chart) -> Result<Vec<StrainEvent>, StrainError> {
    if !(1..=18).contains(&chart.keys) {
        return Err(StrainError("lane count must be between 1 and 18".into()));
    }
    let mut events = Vec::with_capacity(chart.hit_objects.len());
    for object in &chart.hit_objects {
        if object.column >= chart.keys
            || object.time < 0
            || object.end_time < object.time
            || (!object.is_hold && object.end_time != object.time)
            || (object.is_hold && object.end_time <= object.time)
        {
            return Err(StrainError(
                "chart contains invalid lane or note timing".into(),
            ));
        }
        events.push(StrainEvent {
            time_ms: object.time,
            end_ms: if object.is_hold {
                object.end_time
            } else {
                object.time
            },
            lane: object.column,
        });
    }
    events.sort_by_key(|e| (e.time_ms, e.lane, e.end_ms));
    validate_overlaps(&events)?;
    if chart
        .timing_points
        .iter()
        .any(|p| !p.time.is_finite() || !p.beat_length.is_finite() || p.beat_length == 0.0)
    {
        return Err(StrainError("chart contains malformed timing points".into()));
    }
    Ok(events)
}
pub fn events_from_canonical(chart: &CanonicalChart) -> Result<Vec<StrainEvent>, StrainError> {
    chart.validate().map_err(|e| StrainError(e.to_string()))?;
    if chart.schema_version != 1 {
        return Err(StrainError("unsupported canonical chart schema".into()));
    }
    let events = chart
        .events
        .iter()
        .map(|event| {
            Ok(match event {
                LaneEvent::Tap { time_ms, lane } => StrainEvent {
                    time_ms: *time_ms,
                    end_ms: *time_ms,
                    lane: *lane,
                },
                LaneEvent::Hold {
                    start_ms,
                    end_ms,
                    lane,
                } => {
                    if end_ms <= start_ms {
                        return Err(StrainError(
                            "hold intervals must have positive duration".into(),
                        ));
                    }
                    StrainEvent {
                        time_ms: *start_ms,
                        end_ms: *end_ms,
                        lane: *lane,
                    }
                }
            })
        })
        .collect::<Result<Vec<_>, StrainError>>()?;
    let mut events = events;
    events.sort_by_key(|e| (e.time_ms, e.lane, e.end_ms));
    validate_overlaps(&events)?;
    Ok(events)
}
fn validate_overlaps(events: &[StrainEvent]) -> Result<(), StrainError> {
    let mut ends = vec![None; 18];
    let mut last_starts = vec![None; 18];
    for e in events {
        let lane = usize::from(e.lane);
        if last_starts[lane] == Some(e.time_ms) || ends[lane].is_some_and(|end| e.time_ms < end) {
            return Err(StrainError("events overlap in the same lane".into()));
        }
        last_starts[lane] = Some(e.time_ms);
        if e.end_ms > e.time_ms {
            ends[lane] = Some(e.end_ms);
        }
    }
    Ok(())
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct WindowExplanation {
    pub start_ms: i64,
    pub end_ms: i64,
    pub note_count: usize,
    pub lane_counts: Vec<usize>,
    pub left_hand_load: f64,
    pub right_hand_load: f64,
    pub burst_rate: f64,
    pub recovery_factor: f64,
    pub strain: f64,
    pub density_component: f64,
    pub hand_load_component: f64,
    pub burst_component: f64,
    pub coordination_component: f64,
    pub contributing_lanes: Vec<u8>,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct LaneStrainPoint {
    pub time_ms: i64,
    pub lane: u8,
    pub strain: f64,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct StrainReport {
    pub schema_version: u32,
    pub algorithm: String,
    pub keys: u8,
    pub event_count: usize,
    pub config: StrainConfig,
    pub peak_strain: f64,
    pub star_rating: f64,
    pub density_score: f64,
    pub hand_load_score: f64,
    pub burst_score: f64,
    pub coordination_score: f64,
    pub lane_strain: Vec<LaneStrainPoint>,
    pub windows: Vec<WindowExplanation>,
}

pub fn rate_events(
    keys: u8,
    events: &[StrainEvent],
    config: &StrainConfig,
) -> Result<StrainReport, StrainError> {
    config.validate()?;
    if !(1..=18).contains(&keys) {
        return Err(StrainError("lane count must be between 1 and 18".into()));
    }
    let mut sorted = events.to_vec();
    sorted.sort_by_key(|e| (e.time_ms, e.lane, e.end_ms));
    for e in &sorted {
        if e.lane >= keys || e.time_ms < 0 || e.end_ms < e.time_ms {
            return Err(StrainError("event has invalid lane or timing".into()));
        }
    }
    validate_overlaps(&sorted)?;
    if sorted.is_empty() {
        return Ok(StrainReport {
            schema_version: REPORT_SCHEMA_VERSION,
            algorithm: ALGORITHM_VERSION.into(),
            keys,
            event_count: 0,
            config: config.clone(),
            peak_strain: 0.0,
            star_rating: 0.0,
            density_score: 0.0,
            hand_load_score: 0.0,
            burst_score: 0.0,
            coordination_score: 0.0,
            lane_strain: Vec::new(),
            windows: Vec::new(),
        });
    }
    let split = (f64::from(keys) * config.hand_split).round() as u8;
    let first = sorted[0].time_ms.div_euclid(config.window_ms) * config.window_ms;
    let last = sorted.last().unwrap().time_ms.div_euclid(config.window_ms) * config.window_ms;
    let mut windows = Vec::new();
    let mut lane_strain = Vec::with_capacity(sorted.len());
    let mut lane_last_time = vec![None::<i64>; usize::from(keys)];
    let mut lane_load = vec![0.0; usize::from(keys)];
    for event in &sorted {
        let lane = usize::from(event.lane);
        let elapsed = lane_last_time[lane].map_or(0, |last| event.time_ms.saturating_sub(last));
        lane_load[lane] *=
            (-std::f64::consts::LN_2 * elapsed as f64 / config.lane_decay_half_life_ms).exp();
        lane_load[lane] += 1.0
            + if event.end_ms > event.time_ms {
                config.hold_weight
                    * (event.end_ms.saturating_sub(event.time_ms) as f64 / 1000.0).sqrt()
            } else {
                0.0
            };
        lane_last_time[lane] = Some(event.time_ms);
        lane_strain.push(LaneStrainPoint {
            time_ms: event.time_ms,
            lane: event.lane,
            strain: lane_load[lane],
        });
    }
    let (mut density_score, mut hand_load_score, mut burst_score, mut coordination_score) =
        (0.0_f64, 0.0_f64, 0.0_f64, 0.0_f64);
    let mut previous_load = 0.0;
    let mut start = first;
    while start <= last {
        let end = start.saturating_add(config.window_ms);
        let in_window = sorted
            .iter()
            .filter(|e| e.time_ms >= start && e.time_ms < end)
            .collect::<Vec<_>>();
        let mut lane_counts = vec![0usize; usize::from(keys)];
        let mut left = 0.0;
        let mut right = 0.0;
        for event in &in_window {
            lane_counts[usize::from(event.lane)] += 1;
            let load = 1.0
                + if event.end_ms > event.time_ms {
                    config.hold_weight
                        * (event.end_ms.saturating_sub(event.time_ms) as f64 / 1000.0).sqrt()
                } else {
                    0.0
                };
            if event.lane < split {
                left += load;
            } else {
                right += load;
            }
        }
        let burst_rate = in_window
            .windows(2)
            .filter(|p| p[1].time_ms.saturating_sub(p[0].time_ms) <= 125)
            .count() as f64;
        let density = lane_counts
            .iter()
            .map(|n| {
                (*n as f64 / (config.window_ms as f64 / 1000.0)).powf(2.0 * config.density_exponent)
            })
            .sum::<f64>()
            .sqrt();
        let hand_load = (left * left + right * right).sqrt() / (config.window_ms as f64 / 1000.0);
        let recovery_factor = (-(config.window_ms as f64) / config.recovery_half_life_ms).exp();
        let coordination = if left > 0.0 && right > 0.0 {
            left.min(right)
        } else {
            0.0
        };
        let density_component = config.lane_density_weight * density;
        let hand_load_component = config.hand_load_weight * hand_load;
        let burst_component = config.burst_weight * burst_rate;
        let coordination_component = config.coordination_weight * coordination;
        let strain = density_component
            + hand_load_component
            + burst_component
            + coordination_component
            + previous_load * recovery_factor;
        let contributing_lanes = lane_counts
            .iter()
            .enumerate()
            .filter_map(|(i, n)| (*n > 0).then_some(i as u8))
            .collect();
        windows.push(WindowExplanation {
            start_ms: start,
            end_ms: end,
            note_count: in_window.len(),
            lane_counts,
            left_hand_load: left,
            right_hand_load: right,
            burst_rate,
            recovery_factor,
            strain,
            density_component,
            hand_load_component,
            burst_component,
            coordination_component,
            contributing_lanes,
        });
        previous_load = strain;
        density_score += density_component.powf(1.5);
        hand_load_score += hand_load_component.powf(1.5);
        burst_score += burst_component.powf(1.5);
        coordination_score += coordination_component.powf(1.5);
        if start == last {
            break;
        }
        start = end;
    }
    let peak_strain = windows.iter().map(|w| w.strain).fold(0.0, f64::max);
    let star_rating = config.star_scale
        * (windows.iter().map(|w| w.strain.powf(1.5)).sum::<f64>() / windows.len() as f64)
            .powf(1.0 / 1.5);
    let divisor = windows.len() as f64;
    Ok(StrainReport {
        schema_version: REPORT_SCHEMA_VERSION,
        algorithm: ALGORITHM_VERSION.into(),
        keys,
        event_count: sorted.len(),
        config: config.clone(),
        peak_strain,
        star_rating,
        density_score: config.star_scale * (density_score / divisor).powf(1.0 / 1.5),
        hand_load_score: config.star_scale * (hand_load_score / divisor).powf(1.0 / 1.5),
        burst_score: config.star_scale * (burst_score / divisor).powf(1.0 / 1.5),
        coordination_score: config.star_scale * (coordination_score / divisor).powf(1.0 / 1.5),
        lane_strain,
        windows,
    })
}
pub fn rate_canonical(
    chart: &CanonicalChart,
    config: &StrainConfig,
) -> Result<StrainReport, StrainError> {
    rate_events(chart.keys, &events_from_canonical(chart)?, config)
}

#[cfg(test)]
mod tests {
    use super::*;
    use mania_parser::{HitObject, Metadata};
    #[test]
    fn sparse_burst_and_chord_order_is_monotonic_and_report_is_explainable() {
        let create = |times: &[(i64, u8)]| Chart {
            keys: 4,
            metadata: Metadata::default(),
            hit_objects: times
                .iter()
                .map(|(time, column)| HitObject {
                    time: *time,
                    end_time: *time,
                    column: *column,
                    is_hold: false,
                })
                .collect(),
            ..Chart::default()
        };
        let sparse = rate_events(
            4,
            &events_from_chart(&create(&[(0, 0), (1000, 1)])).unwrap(),
            &StrainConfig::default(),
        )
        .unwrap();
        let burst = rate_events(
            4,
            &events_from_chart(&create(&[(0, 0), (125, 0), (250, 0), (375, 0)])).unwrap(),
            &StrainConfig::default(),
        )
        .unwrap();
        let chord = rate_events(
            4,
            &events_from_chart(&create(&[(0, 0), (0, 1), (0, 2), (0, 3)])).unwrap(),
            &StrainConfig::default(),
        )
        .unwrap();
        assert!(sparse.star_rating < burst.star_rating && sparse.star_rating < chord.star_rating);
        assert_eq!(chord.windows[0].note_count, 4);
        assert_eq!(chord.windows[0].contributing_lanes, vec![0, 1, 2, 3]);
    }
    #[test]
    fn malformed_chart_is_rejected() {
        let chart = Chart {
            keys: 2,
            hit_objects: vec![HitObject {
                time: 100,
                end_time: 100,
                column: 2,
                is_hold: false,
            }],
            ..Chart::default()
        };
        assert!(events_from_chart(&chart).is_err());
    }

    #[test]
    fn coordination_and_lane_strain_are_reported_and_configurable() {
        let coordinated = rate_events(
            4,
            &[
                StrainEvent {
                    time_ms: 0,
                    end_ms: 0,
                    lane: 0,
                },
                StrainEvent {
                    time_ms: 0,
                    end_ms: 0,
                    lane: 3,
                },
                StrainEvent {
                    time_ms: 100,
                    end_ms: 100,
                    lane: 0,
                },
            ],
            &StrainConfig::default(),
        )
        .unwrap();
        assert!(coordinated.coordination_score > 0.0);
        assert_eq!(coordinated.lane_strain.len(), 3);
        assert!(coordinated.lane_strain[2].strain > 1.0);
        assert_eq!(coordinated.windows[0].coordination_component, 0.5);
    }
}
