//! Deterministic, interpretable difficulty ratings over canonical mania events.
use mania_chart_canonicalizer::{CanonicalChart, LaneEvent};
use serde::{Deserialize, Serialize};
use std::fmt;

pub const RATING_SCHEMA_VERSION: u32 = 1;
pub const ALGORITHM_VERSION: &str = "maniaforge-calibrated-difficulty-v1";

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RatingError {
    InvalidChart(String),
    InvalidProfile(String),
}
impl fmt::Display for RatingError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidChart(s) => write!(f, "invalid chart: {s}"),
            Self::InvalidProfile(s) => write!(f, "invalid calibration profile: {s}"),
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
            || p.beat_length_ms <= 0.0
    }) {
        return Err(RatingError::InvalidChart(
            "timing points require finite nonnegative time and positive beat length".into(),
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
}
