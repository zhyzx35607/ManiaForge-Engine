//! Explainable, bounded difficulty calibration for section-level mania features.
use serde::{Deserialize, Serialize};

const MAX_FEATURES: usize = 1_000_000;
const MAX_SECTIONS: usize = 100_000;
const MAX_FEATURE_VALUE: f64 = 1_000_000.0;

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
pub struct SectionFeatures {
    pub start_ms: u64,
    pub objects: u32,
    pub temporal_density: f64,
    pub lane_transitions: f64,
    pub chord_complexity: f64,
    pub hold_interference: f64,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
pub struct FeatureInput {
    pub schema_version: u32,
    pub keys: u8,
    pub sections: Vec<SectionFeatures>,
}

impl FeatureInput {
    pub fn validate(&self) -> Result<(), String> {
        if self.schema_version != 1 {
            return Err("feature schema_version must be 1".into());
        }
        if !(1..=18).contains(&self.keys) {
            return Err("keys must be between 1 and 18".into());
        }
        if self.sections.len() > MAX_SECTIONS {
            return Err("section count exceeds resource limit".into());
        }
        let mut previous = None;
        let mut total = 0usize;
        for section in &self.sections {
            if previous.is_some_and(|time| section.start_ms <= time) {
                return Err("section start_ms values must be strictly increasing".into());
            }
            previous = Some(section.start_ms);
            total = total
                .checked_add(section.objects as usize)
                .ok_or("object count overflow")?;
            if total > MAX_FEATURES {
                return Err("object count exceeds resource limit".into());
            }
            for value in [
                section.temporal_density,
                section.lane_transitions,
                section.chord_complexity,
                section.hold_interference,
            ] {
                if !value.is_finite() || !(0.0..=MAX_FEATURE_VALUE).contains(&value) {
                    return Err("feature values must be finite and between 0 and 1000000".into());
                }
            }
        }
        Ok(())
    }
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
pub struct CalibrationProfile {
    pub schema_version: u32,
    pub name: String,
    pub version: u32,
    pub normalization: [f64; 4],
    pub weights: [f64; 4],
    pub score_min: f64,
    pub score_max: f64,
    pub score_scale: f64,
}

impl CalibrationProfile {
    pub fn balanced() -> Self {
        Self {
            schema_version: 1,
            name: "balanced".into(),
            version: 1,
            normalization: [8.0, 4.0, 2.0, 2.0],
            weights: [0.35, 0.25, 0.25, 0.15],
            score_min: 0.0,
            score_max: 20.0,
            score_scale: 10.0,
        }
    }
    pub fn validate(&self) -> Result<(), String> {
        if self.schema_version != 1 || self.version == 0 || self.name.is_empty() {
            return Err("profile requires schema version 1, a name, and nonzero version".into());
        }
        if self
            .normalization
            .iter()
            .any(|n| !n.is_finite() || *n <= 0.0)
            || self.weights.iter().any(|w| !w.is_finite() || *w < 0.0)
            || self.weights.iter().sum::<f64>() <= 0.0
        {
            return Err(
                "normalization must be positive and weights nonnegative with positive total".into(),
            );
        }
        if !self.score_min.is_finite()
            || !self.score_max.is_finite()
            || self.score_min < 0.0
            || self.score_max <= self.score_min
            || !self.score_scale.is_finite()
            || self.score_scale <= 0.0
        {
            return Err("score range and scale are invalid".into());
        }
        Ok(())
    }
}

#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct Contribution {
    pub temporal_density: f64,
    pub lane_transitions: f64,
    pub chord_complexity: f64,
    pub hold_interference: f64,
}
#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct SectionEvidence {
    pub start_ms: u64,
    pub objects: u32,
    pub normalized: Contribution,
    pub weighted: Contribution,
    pub section_score: f64,
}
#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct DifficultyReport {
    pub schema_version: u32,
    pub algorithm: &'static str,
    pub profile_name: String,
    pub profile_version: u32,
    pub score: f64,
    pub contributions: Contribution,
    pub sections: Vec<SectionEvidence>,
    pub peak_sections: Vec<u64>,
    pub diagnostics: Vec<String>,
}

fn scale(values: [f64; 4], profile: &CalibrationProfile) -> Contribution {
    let sum: f64 = profile.weights.iter().sum();
    let scaled = std::array::from_fn::<_, 4, _>(|i| {
        values[i] / profile.normalization[i] * profile.weights[i] / sum
    });
    Contribution {
        temporal_density: scaled[0],
        lane_transitions: scaled[1],
        chord_complexity: scaled[2],
        hold_interference: scaled[3],
    }
}
fn total(value: &Contribution) -> f64 {
    value.temporal_density
        + value.lane_transitions
        + value.chord_complexity
        + value.hold_interference
}

pub fn calibrate(
    input: &FeatureInput,
    profiles: &[CalibrationProfile],
) -> Result<Vec<DifficultyReport>, String> {
    input.validate()?;
    if profiles.is_empty() || profiles.len() > 64 {
        return Err("provide between 1 and 64 profiles".into());
    }
    for profile in profiles {
        profile.validate()?;
    }
    Ok(profiles
        .iter()
        .map(|profile| {
            let mut sections: Vec<_> = input
                .sections
                .iter()
                .map(|s| {
                    let raw = [
                        s.temporal_density,
                        s.lane_transitions,
                        s.chord_complexity,
                        s.hold_interference,
                    ];
                    let normalized = scale(raw, profile);
                    let section_score = (profile.score_min
                        + (profile.score_max - profile.score_min)
                            * (1.0 - (-total(&normalized) / profile.score_scale).exp()))
                    .clamp(profile.score_min, profile.score_max);
                    SectionEvidence {
                        start_ms: s.start_ms,
                        objects: s.objects,
                        normalized: Contribution {
                            temporal_density: raw[0] / profile.normalization[0],
                            lane_transitions: raw[1] / profile.normalization[1],
                            chord_complexity: raw[2] / profile.normalization[2],
                            hold_interference: raw[3] / profile.normalization[3],
                        },
                        weighted: normalized,
                        section_score,
                    }
                })
                .collect();
            let maxima = [0, 1, 2, 3].map(|i| {
                sections
                    .iter()
                    .map(|s| {
                        [
                            s.normalized.temporal_density,
                            s.normalized.lane_transitions,
                            s.normalized.chord_complexity,
                            s.normalized.hold_interference,
                        ][i]
                    })
                    .fold(0.0, f64::max)
            });
            let contributions = scale(maxima, profile);
            let score = (profile.score_min
                + (profile.score_max - profile.score_min)
                    * (1.0 - (-total(&contributions) / profile.score_scale).exp()))
            .clamp(profile.score_min, profile.score_max);
            let peak = sections.iter().map(|s| s.section_score).fold(0.0, f64::max);
            let peak_sections = sections
                .iter()
                .filter(|s| (s.section_score - peak).abs() < 1e-12)
                .map(|s| s.start_ms)
                .collect();
            sections.shrink_to_fit();
            let mut diagnostics = Vec::new();
            if input.sections.len() < 4 {
                diagnostics.push("sparse_sections".into());
            }
            if input.sections.iter().any(|s| {
                [
                    s.temporal_density,
                    s.lane_transitions,
                    s.chord_complexity,
                    s.hold_interference,
                ]
                .iter()
                .any(|v| *v >= MAX_FEATURE_VALUE)
            }) {
                diagnostics.push("feature_saturation".into());
            }
            DifficultyReport {
                schema_version: 1,
                algorithm: "maniaforge-feature-calibration-v1",
                profile_name: profile.name.clone(),
                profile_version: profile.version,
                score,
                contributions,
                sections: std::mem::take(&mut sections),
                peak_sections,
                diagnostics,
            }
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    fn input(load: f64) -> FeatureInput {
        FeatureInput {
            schema_version: 1,
            keys: 4,
            sections: vec![SectionFeatures {
                start_ms: 0,
                objects: 8,
                temporal_density: load,
                lane_transitions: load / 2.0,
                chord_complexity: load / 3.0,
                hold_interference: load / 4.0,
            }],
        }
    }
    #[test]
    fn validates_and_reports_monotonic_explainable_bounded_scores() {
        let profile = CalibrationProfile::balanced();
        let low = calibrate(&input(2.0), std::slice::from_ref(&profile))
            .unwrap()
            .remove(0);
        let high = calibrate(&input(8.0), &[profile]).unwrap().remove(0);
        assert!(high.score > low.score && high.score <= 20.0);
        let sum = high.contributions.temporal_density
            + high.contributions.lane_transitions
            + high.contributions.chord_complexity
            + high.contributions.hold_interference;
        assert!(sum > 0.0 && !high.peak_sections.is_empty());
        let mut invalid = input(1.0);
        invalid.sections[0].temporal_density = f64::NAN;
        assert!(calibrate(&invalid, &[CalibrationProfile::balanced()]).is_err());
    }
}
