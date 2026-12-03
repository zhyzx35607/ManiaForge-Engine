//! Deterministic, interpretable difficulty ratings over canonical mania events.
use mania_chart_canonicalizer::{CanonicalChart, LaneEvent};
use mania_parser::Chart;
use serde::{Deserialize, Serialize};
use std::fmt;

pub const RATING_SCHEMA_VERSION: u32 = 1;
pub const STRAIN_REPORT_SCHEMA_VERSION: u32 = 1;
pub const ALGORITHM_VERSION: &str = "maniaforge-calibrated-difficulty-v1";
pub const STRAIN_ALGORITHM_VERSION: &str = "maniaforge-lane-strain-v1";

/// Configuration for the event-level strain model. All weights are explicit so
/// reports can be reproduced without training data or hidden calibration.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct StrainConfig {
    pub section_ms: i64,
    pub decay_ms: f64,
    pub density_weight: f64,
    pub hand_transition_weight: f64,
    pub chord_weight: f64,
    pub hold_weight: f64,
    pub aggregation_power: f64,
}
impl Default for StrainConfig {
    fn default() -> Self {
        Self {
            section_ms: 400,
            decay_ms: 1000.0,
            density_weight: 1.0,
            hand_transition_weight: 1.0,
            chord_weight: 1.0,
            hold_weight: 1.0,
            aggregation_power: 4.0,
        }
    }
}
impl StrainConfig {
    pub fn validate(&self) -> Result<(), RatingError> {
        let weights = [
            self.density_weight,
            self.hand_transition_weight,
            self.chord_weight,
            self.hold_weight,
        ];
        let weight_sum = weights.iter().sum::<f64>();
        if self.section_ms <= 0
            || !self.decay_ms.is_finite()
            || self.decay_ms <= 0.0
            || !self.aggregation_power.is_finite()
            || self.aggregation_power < 1.0
            || weights
                .iter()
                .any(|weight| !weight.is_finite() || *weight < 0.0)
            || !weight_sum.is_finite()
            || weight_sum <= 0.0
        {
            return Err(RatingError::InvalidStrainConfig(
                "section and decay intervals must be positive, aggregation_power must be at least 1, and feature weights must be finite, nonnegative, and have a finite positive sum".into(),
            ));
        }
        Ok(())
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct EventExplanation {
    pub event_index: usize,
    pub time_ms: i64,
    pub lane: u8,
    pub density: f64,
    pub hand_transition: f64,
    pub chord_load: f64,
    pub hold_occupancy: f64,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct StrainSection {
    pub start_ms: i64,
    pub event_count: usize,
    pub density: f64,
    pub hand_transition: f64,
    pub chord_load: f64,
    pub hold_occupancy: f64,
    pub total: f64,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct StrainReport {
    pub schema_version: u32,
    pub algorithm: String,
    pub keys: u8,
    pub event_count: usize,
    pub config: StrainConfig,
    pub lane_strain: Vec<f64>,
    pub events: Vec<EventExplanation>,
    pub sections: Vec<StrainSection>,
    pub peak_section: Option<StrainSection>,
    pub density_rating: f64,
    pub hand_transition_rating: f64,
    pub chord_rating: f64,
    pub hold_rating: f64,
    pub contributions: FeatureContributions,
    pub star_rating: f64,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct FeatureContributions {
    pub density: f64,
    pub hand_transition: f64,
    pub chord: f64,
    pub hold: f64,
}

/// Calculate deterministic lane strain and explain each feature contribution.
pub fn rate_strain(
    chart: &CanonicalChart,
    config: &StrainConfig,
) -> Result<StrainReport, RatingError> {
    validate_chart(chart)?;
    config.validate()?;
    let weights = [
        config.density_weight,
        config.hand_transition_weight,
        config.chord_weight,
        config.hold_weight,
    ];
    let weight_sum = weights.iter().sum::<f64>();
    let normalized_weights = weights.map(|weight| weight / weight_sum);
    let mut ordered: Vec<(usize, i64, i64, u8)> = chart
        .events
        .iter()
        .enumerate()
        .map(|(i, e)| match e {
            LaneEvent::Tap { time_ms, lane } => (i, *time_ms, *time_ms, *lane),
            LaneEvent::Hold {
                start_ms,
                end_ms,
                lane,
            } => (i, *start_ms, *end_ms, *lane),
        })
        .collect();
    ordered.sort_by_key(|(i, t, _, l)| (*t, *l, *i));
    let mut lane_last = vec![None::<i64>; usize::from(chart.keys)];
    let mut lane_strain = vec![0.0; usize::from(chart.keys)];
    let mut explanations = Vec::with_capacity(ordered.len());
    let mut sections = Vec::new();
    let mut previous_hand = None;
    let mut cursor = 0;
    while cursor < ordered.len() {
        let section_index = ordered[cursor].1.div_euclid(config.section_ms);
        let section_start = section_index * config.section_ms;
        let mut section = StrainSection {
            start_ms: section_start,
            event_count: 0,
            density: 0.0,
            hand_transition: 0.0,
            chord_load: 0.0,
            hold_occupancy: 0.0,
            total: 0.0,
        };
        while cursor < ordered.len()
            && ordered[cursor].1.div_euclid(config.section_ms) == section_index
        {
            let time = ordered[cursor].1;
            let mut end = cursor + 1;
            while end < ordered.len() && ordered[end].1 == time {
                end += 1;
            }
            let count = end - cursor;
            let hand_boundary = usize::from(chart.keys).div_ceil(2);
            let has_left_hand = ordered[cursor..end]
                .iter()
                .any(|(_, _, _, lane)| usize::from(*lane) < hand_boundary);
            let has_right_hand = ordered[cursor..end]
                .iter()
                .any(|(_, _, _, lane)| usize::from(*lane) >= hand_boundary);
            let current_hand = match (has_left_hand, has_right_hand) {
                (true, false) => Some(false),
                (false, true) => Some(true),
                _ => None,
            };
            let group_transition = match (previous_hand, current_hand) {
                (Some(previous), Some(current)) if previous != current => 1.0,
                _ => 0.0,
            };
            let event_transition = group_transition / count as f64;
            for &(index, _, hold_end, lane) in &ordered[cursor..end] {
                let li = usize::from(lane);
                let gap = lane_last[li].map_or(config.decay_ms, |last| {
                    time.saturating_sub(last).max(1) as f64
                });
                let density =
                    (1000.0 / gap).min(20.0) + lane_strain[li] * (-gap / config.decay_ms).exp();
                if !density.is_finite() {
                    return Err(RatingError::InvalidStrainConfig(
                        "lane strain exceeds the finite numeric range".into(),
                    ));
                }
                lane_strain[li] = density;
                let chord = count.saturating_sub(1) as f64 / f64::from(chart.keys);
                let hold = hold_end.saturating_sub(time) as f64 / config.decay_ms;
                if !hold.is_finite() {
                    return Err(RatingError::InvalidStrainConfig(
                        "hold occupancy exceeds the finite numeric range for this decay interval"
                            .into(),
                    ));
                }
                section.density += density;
                section.hand_transition += event_transition;
                section.chord_load += chord;
                section.hold_occupancy += hold;
                if !section.density.is_finite()
                    || !section.hand_transition.is_finite()
                    || !section.chord_load.is_finite()
                    || !section.hold_occupancy.is_finite()
                {
                    return Err(RatingError::InvalidStrainConfig(
                        "section feature accumulation exceeds the finite numeric range".into(),
                    ));
                }
                explanations.push(EventExplanation {
                    event_index: index,
                    time_ms: time,
                    lane,
                    density,
                    hand_transition: event_transition,
                    chord_load: chord,
                    hold_occupancy: hold,
                });
                lane_last[li] = Some(time);
            }
            previous_hand = current_hand;
            section.event_count += count;
            cursor = end;
        }
        let norm = (section.event_count.max(1) as f64).sqrt();
        section.density /= norm;
        section.hand_transition /= norm;
        section.chord_load /= norm;
        section.hold_occupancy /= norm;
        sections.push(section);
    }
    let aggregate = |get: fn(&StrainSection) -> f64| -> f64 {
        if sections.is_empty() {
            return 0.0;
        }
        let peak = sections.iter().map(get).fold(0.0_f64, f64::max);
        if peak == 0.0 {
            return 0.0;
        }
        peak * (sections
            .iter()
            .map(|section| (get(section) / peak).powf(config.aggregation_power))
            .sum::<f64>()
            / sections.len() as f64)
            .powf(1.0 / config.aggregation_power)
    };
    let density_rating = aggregate(|s| s.density);
    let hand_transition_rating = aggregate(|s| s.hand_transition);
    let chord_rating = aggregate(|s| s.chord_load);
    let hold_rating = aggregate(|s| s.hold_occupancy);
    let contributions = FeatureContributions {
        density: density_rating * normalized_weights[0],
        hand_transition: hand_transition_rating * normalized_weights[1],
        chord: chord_rating * normalized_weights[2],
        hold: hold_rating * normalized_weights[3],
    };
    let star_rating = contributions.density
        + contributions.hand_transition
        + contributions.chord
        + contributions.hold;
    for section in &mut sections {
        let values = [
            section.density,
            section.hand_transition,
            section.chord_load,
            section.hold_occupancy,
        ];
        let peak = values.iter().copied().fold(0.0_f64, f64::max);
        section.total = if peak == 0.0 {
            0.0
        } else {
            peak * values
                .iter()
                .zip(normalized_weights)
                .map(|(value, weight)| (value / peak) * weight)
                .sum::<f64>()
        };
    }
    let peak_section = sections
        .iter()
        .cloned()
        .max_by(|a, b| a.total.total_cmp(&b.total));
    Ok(StrainReport {
        schema_version: STRAIN_REPORT_SCHEMA_VERSION,
        algorithm: STRAIN_ALGORITHM_VERSION.into(),
        keys: chart.keys,
        event_count: ordered.len(),
        config: config.clone(),
        lane_strain,
        events: explanations,
        sections,
        peak_section,
        density_rating,
        hand_transition_rating,
        chord_rating,
        hold_rating,
        contributions,
        star_rating,
    })
}

/// Rates the parser's chart representation after rejecting normalization diagnostics.
pub fn rate_parsed_chart(
    chart: &Chart,
    config: &StrainConfig,
) -> Result<StrainReport, RatingError> {
    if chart.hit_objects.iter().any(|object| {
        (!object.is_hold && object.end_time != object.time)
            || (object.is_hold && object.end_time <= object.time)
    }) {
        return Err(RatingError::InvalidChart(
            "parsed chart contains an invalid tap or hold duration".into(),
        ));
    }
    let normalized = CanonicalChart::from_chart(chart.clone())
        .map_err(|error| RatingError::InvalidChart(error.to_string()))?;
    if let Some(diagnostic) = normalized.diagnostics.first() {
        return Err(RatingError::InvalidChart(diagnostic.message.clone()));
    }
    rate_strain(&normalized.chart, config)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RatingError {
    InvalidChart(String),
    InvalidProfile(String),
    InvalidStrainConfig(String),
}
impl fmt::Display for RatingError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidChart(s) => write!(f, "invalid chart: {s}"),
            Self::InvalidProfile(s) => write!(f, "invalid calibration profile: {s}"),
            Self::InvalidStrainConfig(s) => write!(f, "invalid strain configuration: {s}"),
        }
    }
}
impl std::error::Error for RatingError {}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct CalibrationProfile {
    pub schema_version: u32,
    pub id: String,
    pub dimensions: [DimensionCalibration; 5],
    pub overall_weights: [f64; 5],
    pub low_evidence_events: usize,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct DimensionCalibration {
    pub name: String,
    pub scale: f64,
    pub offset: f64,
    pub expected_min: f64,
    pub expected_max: f64,
}
impl Default for CalibrationProfile {
    fn default() -> Self {
        Self {
            schema_version: 1,
            id: "open-reference-4k-v1".into(),
            dimensions: [
                dim("lane_density", 0.35, 0.0, 0.0, 8.0),
                dim("chord_demand", 2.0, 0.0, 0.0, 4.0),
                dim("hand_transition", 4.0, 0.0, 0.0, 1.0),
                dim("burst_strain", 0.5, 0.0, 0.0, 10.0),
                dim("timing_concentration", 3.0, 0.0, 0.0, 1.0),
            ],
            overall_weights: [0.25, 0.2, 0.2, 0.2, 0.15],
            low_evidence_events: 24,
        }
    }
}
fn dim(
    name: &str,
    scale: f64,
    offset: f64,
    expected_min: f64,
    expected_max: f64,
) -> DimensionCalibration {
    DimensionCalibration {
        name: name.into(),
        scale,
        offset,
        expected_min,
        expected_max,
    }
}
impl CalibrationProfile {
    pub fn validate(&self) -> Result<(), RatingError> {
        if self.schema_version != 1 || self.id.trim().is_empty() {
            return Err(RatingError::InvalidProfile(
                "schema_version must be 1 and id must be nonempty".into(),
            ));
        }
        let names = [
            "lane_density",
            "chord_demand",
            "hand_transition",
            "burst_strain",
            "timing_concentration",
        ];
        for (i, d) in self.dimensions.iter().enumerate() {
            if d.name != names[i]
                || !d.scale.is_finite()
                || d.scale <= 0.0
                || !d.offset.is_finite()
                || !d.expected_min.is_finite()
                || !d.expected_max.is_finite()
                || d.expected_min < 0.0
                || d.expected_max <= d.expected_min
            {
                return Err(RatingError::InvalidProfile(format!(
                    "invalid calibration for {}",
                    names[i]
                )));
            }
        }
        if self
            .overall_weights
            .iter()
            .any(|w| !w.is_finite() || *w < 0.0)
            || self.overall_weights.iter().sum::<f64>() <= 0.0
        {
            return Err(RatingError::InvalidProfile(
                "overall weights must be finite, nonnegative, and have positive sum".into(),
            ));
        }
        Ok(())
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct FeatureVector {
    pub lane_density: f64,
    pub chord_demand: f64,
    pub hand_transition: f64,
    pub burst_strain: f64,
    pub timing_concentration: f64,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct DimensionRating {
    pub name: String,
    pub raw_feature: f64,
    pub rating: f64,
    pub contribution: f64,
    pub out_of_range: bool,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct RatingReport {
    pub schema_version: u32,
    pub algorithm: String,
    pub profile_id: String,
    pub event_count: usize,
    pub features: FeatureVector,
    pub dimensions: Vec<DimensionRating>,
    pub overall_rating: f64,
    pub diagnostics: Vec<String>,
}

pub fn extract_features(chart: &CanonicalChart) -> Result<FeatureVector, RatingError> {
    validate_chart(chart)?;
    let mut ev: Vec<(i64, u8, i64)> = chart
        .events
        .iter()
        .map(|e| match e {
            LaneEvent::Tap { time_ms, lane } => (*time_ms, *lane, *time_ms),
            LaneEvent::Hold {
                start_ms,
                end_ms,
                lane,
            } => (*start_ms, *lane, *end_ms),
        })
        .collect();
    ev.sort_unstable();
    let n = ev.len();
    if n == 0 {
        return Ok(FeatureVector {
            lane_density: 0.0,
            chord_demand: 0.0,
            hand_transition: 0.0,
            burst_strain: 0.0,
            timing_concentration: 0.0,
        });
    }
    let lanes = usize::from(chart.keys);
    let concentration = timing_concentration(&ev);
    let mut gaps = Vec::new();
    let mut per_lane = vec![None::<i64>; lanes];
    let transitions = ev
        .windows(2)
        .map(|pair| {
            (f64::from(pair[1].1) - f64::from(pair[0].1)).abs()
                / lanes.saturating_sub(1).max(1) as f64
        })
        .collect::<Vec<_>>();
    let mut chord_sum = 0.0;
    let mut idx = 0;
    while idx < n {
        let t = ev[idx].0;
        let mut end = idx + 1;
        while end < n && ev[end].0 == t {
            end += 1;
        }
        let size = end - idx;
        chord_sum += (size.saturating_sub(1) as f64) / (lanes.saturating_sub(1).max(1) as f64);
        for &(_, lane, _) in &ev[idx..end] {
            let l = usize::from(lane);
            if let Some(last) = per_lane[l] {
                let gap = t.saturating_sub(last);
                if gap > 0 {
                    gaps.push(gap as f64);
                }
            }
            per_lane[l] = Some(t);
        }
        idx = end;
    }
    let duration = (ev[n - 1].0 - ev[0].0).max(1) as f64;
    let density = n as f64 / (duration / 1000.0).max(1.0);
    let mean_gap = if gaps.is_empty() {
        1000.0
    } else {
        gaps.iter().sum::<f64>() / gaps.len() as f64
    };
    let short = gaps.iter().filter(|g| **g <= 125.0).count() as f64 / gaps.len().max(1) as f64;
    Ok(FeatureVector {
        lane_density: density,
        chord_demand: chord_sum / n as f64,
        hand_transition: transitions.iter().sum::<f64>() / transitions.len().max(1) as f64,
        burst_strain: (1000.0 / mean_gap) * short,
        timing_concentration: concentration,
    })
}

fn timing_concentration(events: &[(i64, u8, i64)]) -> f64 {
    if events.is_empty() {
        return 0.0;
    }
    let mut window_counts = std::collections::BTreeMap::<i64, usize>::new();
    for (time, _, _) in events {
        *window_counts.entry(time.div_euclid(1000)).or_default() += 1;
    }
    window_counts.values().copied().max().unwrap_or(0) as f64 / events.len() as f64
}
pub fn rate_chart(
    chart: &CanonicalChart,
    profile: &CalibrationProfile,
) -> Result<RatingReport, RatingError> {
    profile.validate()?;
    let features = extract_features(chart)?;
    let raw = [
        features.lane_density,
        features.chord_demand,
        features.hand_transition,
        features.burst_strain,
        features.timing_concentration,
    ];
    let weight_sum = profile.overall_weights.iter().sum::<f64>();
    let mut dimensions = Vec::new();
    let mut overall = 0.0;
    for i in 0..5 {
        let c = &profile.dimensions[i];
        let rating = (raw[i] * c.scale + c.offset).max(0.0);
        let contribution = rating * profile.overall_weights[i] / weight_sum;
        overall += contribution;
        dimensions.push(DimensionRating {
            name: c.name.clone(),
            raw_feature: raw[i],
            rating,
            contribution,
            out_of_range: raw[i] < c.expected_min || raw[i] > c.expected_max,
        });
    }
    let mut diagnostics = Vec::new();
    if chart.events.len() < profile.low_evidence_events {
        diagnostics.push("low_evidence".into());
    }
    for d in &dimensions {
        if d.out_of_range {
            diagnostics.push(format!("out_of_range:{}", d.name));
        }
    }
    Ok(RatingReport {
        schema_version: RATING_SCHEMA_VERSION,
        algorithm: ALGORITHM_VERSION.into(),
        profile_id: profile.id.clone(),
        event_count: chart.events.len(),
        features,
        dimensions,
        overall_rating: overall,
        diagnostics,
    })
}
fn validate_chart(c: &CanonicalChart) -> Result<(), RatingError> {
    if c.schema_version != 1 || !(1..=18).contains(&c.keys) {
        return Err(RatingError::InvalidChart(
            "schema version must be 1 and keys must be in 1..=18".into(),
        ));
    }
    c.validate()
        .map_err(|error| RatingError::InvalidChart(error.to_string()))?;
    let mut events = Vec::new();
    for e in &c.events {
        let (t, l, end) = match e {
            LaneEvent::Tap { time_ms, lane } => (*time_ms, *lane, *time_ms),
            LaneEvent::Hold {
                start_ms,
                end_ms,
                lane,
            } => (*start_ms, *lane, *end_ms),
        };
        if t < 0 || l >= c.keys || end < t || matches!(e, LaneEvent::Hold { .. }) && end == t {
            return Err(RatingError::InvalidChart(
                "event has invalid time, lane, or hold duration".into(),
            ));
        }
        events.push((t, l, end));
    }
    events.sort_unstable();
    let mut busy = vec![-1_i64; usize::from(c.keys)];
    let mut last = vec![None; usize::from(c.keys)];
    for (t, l, end) in events {
        let i = usize::from(l);
        if t < busy[i] || last[i] == Some(t) {
            return Err(RatingError::InvalidChart(
                "events overlap or duplicate a lane timestamp".into(),
            ));
        }
        busy[i] = end;
        last[i] = Some(t);
    }
    if c.timing_points.iter().any(|p| {
        !p.time_ms.is_finite()
            || p.time_ms < 0.0
            || !p.beat_length_ms.is_finite()
            || p.beat_length_ms == 0.0
            || (p.uninherited && p.beat_length_ms < 0.0)
    }) {
        return Err(RatingError::InvalidChart(
            "timing points require finite nonnegative time and valid beat lengths".into(),
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use mania_chart_canonicalizer::CanonicalTimingPoint;
    use mania_parser::Metadata;
    fn chart(events: Vec<LaneEvent>) -> CanonicalChart {
        CanonicalChart {
            schema_version: 1,
            keys: 4,
            metadata: Metadata::default(),
            timing_points: vec![CanonicalTimingPoint {
                time_ms: 0.0,
                beat_length_ms: 500.0,
                uninherited: true,
            }],
            events,
            long_notes: vec![],
        }
    }
    #[test]
    fn ratings_explain_contributions_and_validate_inputs() {
        let c = chart(vec![
            LaneEvent::Tap {
                time_ms: 0,
                lane: 0,
            },
            LaneEvent::Tap {
                time_ms: 100,
                lane: 3,
            },
            LaneEvent::Tap {
                time_ms: 200,
                lane: 0,
            },
            LaneEvent::Tap {
                time_ms: 300,
                lane: 3,
            },
        ]);
        let r = rate_chart(&c, &CalibrationProfile::default()).unwrap();
        assert_eq!(r.dimensions.len(), 5);
        assert!(
            (r.dimensions.iter().map(|d| d.contribution).sum::<f64>() - r.overall_rating).abs()
                < 1e-12
        );
        let bad = CalibrationProfile {
            overall_weights: [0.0; 5],
            ..CalibrationProfile::default()
        };
        assert!(matches!(
            rate_chart(&c, &bad),
            Err(RatingError::InvalidProfile(_))
        ));
        let mut malformed = c;
        malformed.events.push(LaneEvent::Tap {
            time_ms: 0,
            lane: 0,
        });
        assert!(matches!(
            extract_features(&malformed),
            Err(RatingError::InvalidChart(_))
        ));
    }

    #[test]
    fn timing_concentration_is_independent_of_density_and_chord_demand() {
        let sparse = chart(vec![
            LaneEvent::Tap {
                time_ms: 0,
                lane: 0,
            },
            LaneEvent::Tap {
                time_ms: 100,
                lane: 1,
            },
            LaneEvent::Tap {
                time_ms: 1_000,
                lane: 0,
            },
            LaneEvent::Tap {
                time_ms: 1_100,
                lane: 1,
            },
        ]);
        let mut dense = sparse.clone();
        dense.events.extend([
            LaneEvent::Tap {
                time_ms: 200,
                lane: 2,
            },
            LaneEvent::Tap {
                time_ms: 300,
                lane: 3,
            },
            LaneEvent::Tap {
                time_ms: 1_200,
                lane: 2,
            },
            LaneEvent::Tap {
                time_ms: 1_300,
                lane: 3,
            },
        ]);
        let mut chorded = sparse.clone();
        chorded.events.extend([
            LaneEvent::Tap {
                time_ms: 0,
                lane: 2,
            },
            LaneEvent::Tap {
                time_ms: 100,
                lane: 3,
            },
            LaneEvent::Tap {
                time_ms: 1_000,
                lane: 2,
            },
            LaneEvent::Tap {
                time_ms: 1_100,
                lane: 3,
            },
        ]);

        let sparse_features = extract_features(&sparse).unwrap();
        let dense_features = extract_features(&dense).unwrap();
        let chorded_features = extract_features(&chorded).unwrap();
        assert_ne!(sparse_features.lane_density, dense_features.lane_density);
        assert_ne!(sparse_features.chord_demand, chorded_features.chord_demand);
        assert_eq!(sparse_features.timing_concentration, 0.5);
        assert_eq!(
            dense_features.timing_concentration,
            sparse_features.timing_concentration
        );
        assert_eq!(
            chorded_features.timing_concentration,
            sparse_features.timing_concentration
        );
    }

    #[test]
    fn strain_contributions_increase_with_isolated_density_chord_and_hold_changes() {
        let density_only = StrainConfig {
            hand_transition_weight: 0.0,
            chord_weight: 0.0,
            hold_weight: 0.0,
            ..StrainConfig::default()
        };
        let slow_repeats = chart(vec![
            LaneEvent::Tap {
                time_ms: 0,
                lane: 0,
            },
            LaneEvent::Tap {
                time_ms: 500,
                lane: 0,
            },
        ]);
        let fast_repeats = chart(vec![
            LaneEvent::Tap {
                time_ms: 0,
                lane: 0,
            },
            LaneEvent::Tap {
                time_ms: 100,
                lane: 0,
            },
        ]);
        let chord_only = StrainConfig {
            density_weight: 0.0,
            hand_transition_weight: 0.0,
            hold_weight: 0.0,
            ..StrainConfig::default()
        };
        let two_note_chord = chart(vec![
            LaneEvent::Tap {
                time_ms: 0,
                lane: 0,
            },
            LaneEvent::Tap {
                time_ms: 0,
                lane: 1,
            },
        ]);
        let three_note_chord = chart(vec![
            LaneEvent::Tap {
                time_ms: 0,
                lane: 0,
            },
            LaneEvent::Tap {
                time_ms: 0,
                lane: 1,
            },
            LaneEvent::Tap {
                time_ms: 0,
                lane: 2,
            },
        ]);
        let hold_only = StrainConfig {
            density_weight: 0.0,
            hand_transition_weight: 0.0,
            chord_weight: 0.0,
            ..StrainConfig::default()
        };
        let short_hold = chart(vec![LaneEvent::Hold {
            start_ms: 0,
            end_ms: 250,
            lane: 0,
        }]);
        let long_hold = chart(vec![LaneEvent::Hold {
            start_ms: 0,
            end_ms: 1000,
            lane: 0,
        }]);

        let slow = rate_strain(&slow_repeats, &density_only).unwrap();
        let fast = rate_strain(&fast_repeats, &density_only).unwrap();
        assert_eq!(fast, rate_strain(&fast_repeats, &density_only).unwrap());
        assert!(fast.contributions.density > slow.contributions.density);

        let smaller_chord = rate_strain(&two_note_chord, &chord_only).unwrap();
        let larger_chord = rate_strain(&three_note_chord, &chord_only).unwrap();
        assert!(larger_chord.contributions.chord > smaller_chord.contributions.chord);

        let shorter = rate_strain(&short_hold, &hold_only).unwrap();
        let longer = rate_strain(&long_hold, &hold_only).unwrap();
        assert!(longer.contributions.hold > shorter.contributions.hold);

        for report in [fast, larger_chord, longer] {
            let contribution_sum = report.contributions.density
                + report.contributions.hand_transition
                + report.contributions.chord
                + report.contributions.hold;
            assert!((contribution_sum - report.star_rating).abs() < 1e-12);
        }
    }

    #[test]
    fn simultaneous_chords_do_not_create_internal_hand_transitions() {
        let chord = chart(vec![
            LaneEvent::Tap {
                time_ms: 0,
                lane: 0,
            },
            LaneEvent::Tap {
                time_ms: 100,
                lane: 0,
            },
            LaneEvent::Tap {
                time_ms: 100,
                lane: 3,
            },
        ]);
        let report = rate_strain(&chord, &StrainConfig::default()).unwrap();
        let chord_events = report
            .events
            .iter()
            .filter(|event| event.time_ms == 100)
            .collect::<Vec<_>>();
        assert_eq!(chord_events.len(), 2);
        assert!(chord_events
            .iter()
            .all(|event| event.hand_transition == 0.0));
    }

    #[test]
    fn section_boundary_handles_the_largest_valid_timestamp() {
        let chart = chart(vec![LaneEvent::Tap {
            time_ms: i64::MAX,
            lane: 0,
        }]);
        let report = rate_strain(&chart, &StrainConfig::default()).unwrap();
        assert_eq!(report.sections[0].start_ms, i64::MAX / 400 * 400);
        assert_eq!(report.event_count, 1);
    }

    #[test]
    fn rates_parser_charts_and_rejects_malformed_note_ranges() {
        let parsed = mania_parser::parse(
            "osu file format v14\n[General]\nMode:3\n[Difficulty]\nCircleSize:4\n[HitObjects]\n64,192,0,1,0\n192,192,100,128,0,500:0:0:0:0:",
        )
        .unwrap();
        let report = rate_parsed_chart(&parsed, &StrainConfig::default()).unwrap();
        assert_eq!(report.event_count, 2);
        assert!(report.hold_rating > 0.0);

        let mut malformed = parsed;
        malformed.hit_objects[0].end_time = 1;
        assert!(matches!(
            rate_parsed_chart(&malformed, &StrainConfig::default()),
            Err(RatingError::InvalidChart(_))
        ));
    }
}
