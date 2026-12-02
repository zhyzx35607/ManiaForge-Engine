//! Lane-permutation-invariant chart fingerprints and explainable similarity scoring.
use mania_parser::Chart;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub const FINGERPRINT_VERSION: u8 = 1;
const MAX_EVENTS: usize = 1_000_000;
const MAX_BINS_PER_FAMILY: usize = 4096;

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum TimeNormalization {
    #[default]
    Beats,
    Milliseconds,
}

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum LaneNormalization {
    #[default]
    PermutationInvariant,
    Absolute,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct FingerprintConfig {
    /// Beat subdivisions used for coarse, medium, and fine event-density features.
    pub resolutions: [u16; 3],
    /// Used when the chart has no positive uninherited timing point.
    pub fallback_beat_length_ms: f64,
    pub time_normalization: TimeNormalization,
    pub lane_normalization: LaneNormalization,
}

impl Default for FingerprintConfig {
    fn default() -> Self {
        Self {
            resolutions: [1, 4, 16],
            fallback_beat_length_ms: 500.0,
            time_normalization: TimeNormalization::Beats,
            lane_normalization: LaneNormalization::PermutationInvariant,
        }
    }
}

impl FingerprintConfig {
    pub fn validate(&self) -> Result<(), SimilarityError> {
        if self.resolutions.contains(&0)
            || self
                .resolutions
                .iter()
                .any(|r| usize::from(*r) > MAX_BINS_PER_FAMILY)
        {
            return Err(SimilarityError("resolutions must be in 1..=4096".into()));
        }
        if !self.fallback_beat_length_ms.is_finite() || self.fallback_beat_length_ms <= 0.0 {
            return Err(SimilarityError(
                "fallback beat length must be finite and positive".into(),
            ));
        }
        Ok(())
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SimilarityError(pub String);
impl std::fmt::Display for SimilarityError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}
impl std::error::Error for SimilarityError {}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Fingerprint {
    pub schema_version: u8,
    pub lane_count: u8,
    pub time_normalization: TimeNormalization,
    pub lane_normalization: LaneNormalization,
    pub event_count: usize,
    pub duration_units: f64,
    pub beat_length_ms: f64,
    /// Normalized weighted histograms. Keys are stable, human-readable feature bins.
    pub features: BTreeMap<String, BTreeMap<String, f64>>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct FeatureContribution {
    pub feature: String,
    pub similarity: f64,
    pub weight: f64,
    pub contribution: f64,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct SimilarityReport {
    pub score: f64,
    pub confidence: f64,
    pub ambiguous: bool,
    pub time_compatible: bool,
    pub contributions: Vec<FeatureContribution>,
}

#[derive(Clone, Copy)]
struct Event {
    beat: f64,
    end_beat: f64,
    hold: bool,
}

/// Build a bounded fingerprint after validating lane and time invariants.
pub fn fingerprint_chart(
    chart: &Chart,
    config: &FingerprintConfig,
) -> Result<Fingerprint, SimilarityError> {
    config.validate()?;
    if !(1..=18).contains(&chart.keys) {
        return Err(SimilarityError("chart lane count must be in 1..=18".into()));
    }
    if chart.hit_objects.len() > MAX_EVENTS {
        return Err(SimilarityError(
            "chart exceeds the one-million event limit".into(),
        ));
    }
    if chart.timing_points.len() > 100_000 {
        return Err(SimilarityError(
            "chart exceeds the 100,000 timing point limit".into(),
        ));
    }
    let mut notes = chart.hit_objects.iter().collect::<Vec<_>>();
    notes.sort_by_key(|note| (note.time, note.column, note.end_time, note.is_hold));
    for (i, note) in notes.iter().enumerate() {
        if note.column >= chart.keys {
            return Err(SimilarityError(format!(
                "event {i} lane is outside chart lane count"
            )));
        }
        if note.end_time < note.time || (!note.is_hold && note.end_time != note.time) {
            return Err(SimilarityError(format!(
                "event {i} has an invalid time range"
            )));
        }
    }
    let mut beat_lengths = chart
        .timing_points
        .iter()
        .filter(|point| {
            point.uninherited && point.beat_length.is_finite() && point.beat_length > 0.0
        })
        .map(|point| point.beat_length)
        .collect::<Vec<_>>();
    beat_lengths.sort_by(f64::total_cmp);
    let beat_length_ms = if beat_lengths.is_empty() {
        config.fallback_beat_length_ms
    } else {
        beat_lengths[beat_lengths.len() / 2]
    };
    if !beat_length_ms.is_finite() || beat_length_ms <= 0.0 {
        return Err(SimilarityError(
            "chart timing has an invalid beat length".into(),
        ));
    }
    let origin_ms = notes.first().map_or(0, |note| note.time);
    let time_scale = match config.time_normalization {
        TimeNormalization::Beats => beat_length_ms,
        TimeNormalization::Milliseconds => 1.0,
    };
    let events = notes
        .iter()
        .map(|note| Event {
            beat: (i128::from(note.time) - i128::from(origin_ms)) as f64 / time_scale,
            end_beat: (i128::from(note.end_time) - i128::from(origin_ms)) as f64 / time_scale,
            hold: note.is_hold,
        })
        .collect::<Vec<_>>();
    let duration_units = events
        .iter()
        .map(|event| event.end_beat)
        .fold(0.0_f64, f64::max);
    let groups = group_events(&events);
    let mut features = BTreeMap::new();
    for resolution in config.resolutions {
        let scaled_duration = duration_units * f64::from(resolution);
        let bins = if scaled_duration >= MAX_BINS_PER_FAMILY as f64 {
            MAX_BINS_PER_FAMILY
        } else {
            (scaled_duration.ceil() as usize + 1).clamp(1, MAX_BINS_PER_FAMILY)
        };
        let mut density = vec![0.0; bins];
        for event in &events {
            let index = (event.beat * f64::from(resolution)).floor() as usize;
            density[index.min(bins - 1)] += 1.0;
        }
        insert_vector(&mut features, format!("density_{resolution}"), density);
    }
    let chord_sizes = groups
        .iter()
        .map(|(_, group)| group.len())
        .collect::<Vec<_>>();
    insert_vector(
        &mut features,
        "chord_shape".into(),
        histogram(chord_sizes.iter().map(|size| (*size).min(18))),
    );
    let hold_counts = groups
        .iter()
        .map(|(_, group)| group.iter().filter(|event| event.hold).count().min(18));
    insert_vector(&mut features, "chord_holds".into(), histogram(hold_counts));
    let mut occupancy = vec![0.0; MAX_BINS_PER_FAMILY];
    for event in events.iter().filter(|event| event.hold) {
        let start = (event.beat * 16.0).floor().max(0.0) as usize;
        let end = (event.end_beat * 16.0).ceil().max(start as f64) as usize;
        for bin in occupancy
            .iter_mut()
            .take(end.min(MAX_BINS_PER_FAMILY))
            .skip(start.min(MAX_BINS_PER_FAMILY))
        {
            *bin += 1.0;
        }
    }
    insert_vector(&mut features, "hold_occupancy".into(), occupancy);
    if config.lane_normalization == LaneNormalization::Absolute {
        let mut lane_density = vec![0.0; usize::from(chart.keys)];
        for note in &notes {
            lane_density[usize::from(note.column)] += 1.0;
        }
        insert_vector(&mut features, "lane_density".into(), lane_density);
    }
    let mut transitions = BTreeMap::<String, f64>::new();
    for pair in groups.windows(2) {
        let gap = (pair[1].0 - pair[0].0).max(0.0);
        let gap_bin = (gap * 4.0).floor().min(63.0) as usize;
        let before = pair[0].1.len().min(18);
        let after = pair[1].1.len().min(18);
        *transitions
            .entry(format!("{before}:{after}:{gap_bin}"))
            .or_default() += 1.0;
    }
    normalize(&mut transitions);
    features.insert("transitions".into(), transitions);
    Ok(Fingerprint {
        schema_version: FINGERPRINT_VERSION,
        lane_count: chart.keys,
        time_normalization: config.time_normalization,
        lane_normalization: config.lane_normalization,
        event_count: events.len(),
        duration_units,
        beat_length_ms,
        features,
    })
}

/// Compare fingerprints using normalized histogram intersection and explicit feature weights.
pub fn similarity(a: &Fingerprint, b: &Fingerprint) -> SimilarityReport {
    const WEIGHTS: [(&str, f64); 6] = [
        ("density_1", 0.16),
        ("density_4", 0.20),
        ("density_16", 0.16),
        ("chord_shape", 0.18),
        ("chord_holds", 0.10),
        ("hold_occupancy", 0.08),
    ];
    let mut contributions = Vec::new();
    let mut total_weight = 0.0;
    let mut score = 0.0;
    let time_compatible = a.time_normalization == b.time_normalization;
    for (name, weight) in WEIGHTS.into_iter().chain([("transitions", 0.12)]) {
        let left = a.features.get(name);
        let right = b.features.get(name);
        let feature_score = match (left, right) {
            _ if !time_compatible => 0.0,
            (Some(left), Some(right)) => histogram_intersection(left, right),
            _ => 0.0,
        };
        score += feature_score * weight;
        total_weight += weight;
        contributions.push(FeatureContribution {
            feature: name.into(),
            similarity: feature_score,
            weight,
            contribution: feature_score * weight,
        });
    }
    if a.lane_normalization == LaneNormalization::Absolute
        || b.lane_normalization == LaneNormalization::Absolute
    {
        let lane_score = match (
            a.features.get("lane_density"),
            b.features.get("lane_density"),
        ) {
            (Some(left), Some(right))
                if time_compatible
                    && a.lane_normalization == b.lane_normalization
                    && a.lane_count == b.lane_count =>
            {
                histogram_intersection(left, right)
            }
            _ => 0.0,
        };
        const LANE_WEIGHT: f64 = 0.10;
        score += lane_score * LANE_WEIGHT;
        total_weight += LANE_WEIGHT;
        contributions.push(FeatureContribution {
            feature: "lane_density".into(),
            similarity: lane_score,
            weight: LANE_WEIGHT,
            contribution: lane_score * LANE_WEIGHT,
        });
    }
    score = if total_weight > 0.0 {
        score / total_weight
    } else {
        0.0
    };
    let mut sorted = contributions
        .iter()
        .map(|item| item.similarity)
        .collect::<Vec<_>>();
    sorted.sort_by(f64::total_cmp);
    let disagreement =
        sorted.last().copied().unwrap_or(0.0) - sorted.first().copied().unwrap_or(0.0);
    let duration_similarity = ratio_similarity(a.duration_units, b.duration_units);
    let confidence = (score * (0.75 + 0.25 * duration_similarity)).clamp(0.0, 1.0);
    SimilarityReport {
        score: score.clamp(0.0, 1.0),
        confidence,
        ambiguous: score >= 0.55 && disagreement > 0.65,
        time_compatible,
        contributions,
    }
}

fn group_events(events: &[Event]) -> Vec<(f64, Vec<Event>)> {
    let mut groups: Vec<(f64, Vec<Event>)> = Vec::new();
    for event in events {
        if let Some((_, group)) = groups.last_mut().filter(|(time, _)| *time == event.beat) {
            group.push(*event);
        } else {
            groups.push((event.beat, vec![*event]));
        }
    }
    groups
}

fn histogram(values: impl Iterator<Item = usize>) -> Vec<f64> {
    let mut bins = vec![0.0; 19];
    for value in values {
        bins[value.min(18)] += 1.0;
    }
    bins
}

fn insert_vector(
    features: &mut BTreeMap<String, BTreeMap<String, f64>>,
    name: String,
    values: Vec<f64>,
) {
    let mut bins = values
        .into_iter()
        .enumerate()
        .filter(|(_, value)| *value > 0.0)
        .map(|(index, value)| (index.to_string(), value))
        .collect::<BTreeMap<_, _>>();
    normalize(&mut bins);
    features.insert(name, bins);
}

fn normalize(bins: &mut BTreeMap<String, f64>) {
    let sum = bins.values().sum::<f64>();
    if sum > 0.0 {
        for value in bins.values_mut() {
            *value /= sum;
        }
    }
}

fn histogram_intersection(a: &BTreeMap<String, f64>, b: &BTreeMap<String, f64>) -> f64 {
    a.iter()
        .map(|(key, value)| value.min(b.get(key).copied().unwrap_or(0.0)))
        .sum::<f64>()
        .clamp(0.0, 1.0)
}

fn ratio_similarity(a: f64, b: f64) -> f64 {
    if a <= 0.0 && b <= 0.0 {
        1.0
    } else if a <= 0.0 || b <= 0.0 {
        0.0
    } else {
        (a.min(b) / a.max(b)).clamp(0.0, 1.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mania_parser::{HitObject, TimingPoint};

    fn chart(keys: u8, scale: i64, offset: i64, lanes: &[u8], holds: &[usize]) -> Chart {
        let times = [0, 250, 500, 750, 1000, 1500];
        Chart {
            keys,
            timing_points: vec![TimingPoint {
                time: 0.0,
                beat_length: 500.0 * scale as f64,
                uninherited: true,
            }],
            hit_objects: times
                .iter()
                .enumerate()
                .map(|(index, time)| HitObject {
                    time: offset + time * scale,
                    end_time: offset
                        + (time + if holds.contains(&index) { 500 } else { 0 }) * scale,
                    column: lanes[index % lanes.len()],
                    is_hold: holds.contains(&index),
                })
                .collect(),
            ..Chart::default()
        }
    }

    #[test]
    fn lane_permutation_offset_and_tempo_scale_preserve_rank_and_score() {
        let config = FingerprintConfig::default();
        let source =
            fingerprint_chart(&chart(4, 1, 0, &[0, 1, 2, 3, 0, 2], &[1, 4]), &config).unwrap();
        let transformed =
            fingerprint_chart(&chart(4, 2, 12000, &[3, 1, 0, 2, 3, 0], &[1, 4]), &config).unwrap();
        let unrelated =
            fingerprint_chart(&chart(4, 1, 0, &[0, 0, 0, 0, 0, 0], &[]), &config).unwrap();
        let pair_score = similarity(&source, &transformed).score;
        assert!(pair_score > similarity(&source, &unrelated).score);
        assert!(pair_score > 0.99, "{pair_score}");
        assert_eq!(source.features, transformed.features);
    }

    #[test]
    fn rejects_invalid_lane_and_non_hold_duration() {
        let mut invalid = chart(4, 1, 0, &[0, 1, 2, 3, 0, 2], &[]);
        invalid.hit_objects[0].column = 4;
        assert!(fingerprint_chart(&invalid, &FingerprintConfig::default()).is_err());
        let mut invalid = chart(4, 1, 0, &[0, 1, 2, 3, 0, 2], &[]);
        invalid.hit_objects[0].end_time += 1;
        assert!(fingerprint_chart(&invalid, &FingerprintConfig::default()).is_err());
    }

    #[test]
    fn supports_absolute_lanes_and_millisecond_time_bins() {
        let source_chart = chart(4, 1, 0, &[0, 1, 2, 3, 0, 2], &[1, 4]);
        let permuted_chart = chart(4, 1, 0, &[3, 1, 0, 2, 3, 0], &[1, 4]);
        let config = FingerprintConfig {
            lane_normalization: LaneNormalization::Absolute,
            time_normalization: TimeNormalization::Milliseconds,
            ..FingerprintConfig::default()
        };
        let source = fingerprint_chart(&source_chart, &config).unwrap();
        let permuted = fingerprint_chart(&permuted_chart, &config).unwrap();
        assert!(source.features.contains_key("lane_density"));
        assert!(similarity(&source, &permuted).score < 1.0);
        assert_eq!(source.duration_units, 1500.0);
        let beat_fingerprint =
            fingerprint_chart(&source_chart, &FingerprintConfig::default()).unwrap();
        let incompatible = similarity(&source, &beat_fingerprint);
        assert!(!incompatible.time_compatible);
        assert_eq!(incompatible.score, 0.0);
    }
}
