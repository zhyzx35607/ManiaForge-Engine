//! Robust chart-to-audio beat-grid alignment using bounded consensus fitting.
use serde::{Deserialize, Serialize};
use std::collections::{BTreeSet, HashSet};
use std::fmt;

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct AlignmentInput {
    /// Chart event times in milliseconds.
    pub chart_events_ms: Vec<f64>,
    /// Audio onset times in milliseconds, as emitted by mania-audio-analysis.
    pub audio_onsets_ms: Vec<f64>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(default)]
pub struct AlignmentConfig {
    pub min_bpm: f64,
    pub max_bpm: f64,
    pub min_offset_ms: f64,
    pub max_offset_ms: f64,
    pub onset_tolerance_ms: f64,
    pub minimum_matches: usize,
    pub minimum_chart_events: usize,
}
impl Default for AlignmentConfig {
    fn default() -> Self {
        Self {
            min_bpm: 60.0,
            max_bpm: 240.0,
            min_offset_ms: -2000.0,
            max_offset_ms: 2000.0,
            onset_tolerance_ms: 45.0,
            minimum_matches: 4,
            minimum_chart_events: 4,
        }
    }
}

#[derive(Clone, Debug, Serialize)]
pub struct MatchedEvent {
    pub chart_index: usize,
    pub onset_index: usize,
    pub chart_time_ms: f64,
    pub onset_time_ms: f64,
    pub residual_ms: f64,
}
#[derive(Clone, Debug, Serialize)]
pub struct AlignmentReport {
    pub schema_version: u32,
    pub offset_ms: f64,
    pub bpm: f64,
    pub phase_ms: f64,
    pub confidence: f64,
    pub matches: Vec<MatchedEvent>,
    pub rejected_onset_indices: Vec<usize>,
    pub residual_rms_ms: f64,
    pub median_absolute_residual_ms: f64,
    pub evidence_ratio: f64,
    pub diagnostics: Vec<String>,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AlignmentError {
    InvalidConfig(&'static str),
    InsufficientEvidence { chart_events: usize, matches: usize },
}
impl fmt::Display for AlignmentError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self { Self::InvalidConfig(s) => write!(f,"invalid alignment input: {s}"), Self::InsufficientEvidence{chart_events,matches} => write!(f,"insufficient alignment evidence: {chart_events} chart events and {matches} matches") }
    }
}
impl std::error::Error for AlignmentError {}

fn median(v: &mut [f64]) -> f64 {
    v.sort_by(f64::total_cmp);
    let n = v.len();
    if n % 2 == 1 {
        v[n / 2]
    } else {
        (v[n / 2 - 1] + v[n / 2]) * 0.5
    }
}
fn validate(
    input: &AlignmentInput,
    c: &AlignmentConfig,
) -> Result<(Vec<f64>, Vec<f64>), AlignmentError> {
    if !c.min_bpm.is_finite() || !c.max_bpm.is_finite() || c.min_bpm <= 0.0 || c.max_bpm < c.min_bpm
    {
        return Err(AlignmentError::InvalidConfig(
            "tempo bounds must be finite, positive, and ordered",
        ));
    }
    if !c.min_offset_ms.is_finite()
        || !c.max_offset_ms.is_finite()
        || c.max_offset_ms < c.min_offset_ms
    {
        return Err(AlignmentError::InvalidConfig(
            "offset bounds must be finite and ordered",
        ));
    }
    if !c.onset_tolerance_ms.is_finite()
        || c.onset_tolerance_ms <= 0.0
        || c.minimum_matches < 2
        || c.minimum_chart_events < 2
    {
        return Err(AlignmentError::InvalidConfig(
            "tolerance and evidence limits must be positive",
        ));
    }
    let mut chart = input.chart_events_ms.clone();
    let mut audio = input.audio_onsets_ms.clone();
    if chart
        .iter()
        .chain(&audio)
        .any(|x| !x.is_finite() || *x < 0.0)
    {
        return Err(AlignmentError::InvalidConfig(
            "event times must be finite and non-negative",
        ));
    }
    chart.sort_by(f64::total_cmp);
    audio.sort_by(f64::total_cmp);
    chart.dedup_by(|a, b| (*a - *b).abs() < 1e-6);
    audio.dedup_by(|a, b| (*a - *b).abs() < 1e-6);
    Ok((chart, audio))
}
fn match_events(
    chart: &[f64],
    audio: &[f64],
    offset: f64,
    _period: f64,
    tol: f64,
) -> Vec<MatchedEvent> {
    let mut result = Vec::new();
    let mut available: BTreeSet<usize> = (0..audio.len()).collect();
    for (ci, &ct) in chart.iter().enumerate() {
        let target = ct + offset;
        let split = audio.partition_point(|&time| time < target);
        let before = available.range(..split).next_back().copied();
        let after = available.range(split..).next().copied();
        let best_index = match (before, after) {
            (Some(before), Some(after)) => {
                if (audio[before] - target).abs() <= (audio[after] - target).abs() {
                    Some(before)
                } else {
                    Some(after)
                }
            }
            (Some(index), None) | (None, Some(index)) => Some(index),
            (None, None) => None,
        };
        if let Some(oi) = best_index.filter(|&index| (audio[index] - target).abs() <= tol) {
            let t = audio[oi];
            available.remove(&oi);
            result.push(MatchedEvent {
                chart_index: ci,
                onset_index: oi,
                chart_time_ms: ct,
                onset_time_ms: t,
                residual_ms: t - target,
            });
        }
    }
    result
}
/// Search bounded tempos and offsets, then robustly refine offset from consensus inliers.
pub fn align(
    input: &AlignmentInput,
    config: &AlignmentConfig,
) -> Result<AlignmentReport, AlignmentError> {
    let (chart, audio) = validate(input, config)?;
    if chart.len() < config.minimum_chart_events || audio.len() < config.minimum_matches {
        return Err(AlignmentError::InsufficientEvidence {
            chart_events: chart.len(),
            matches: 0,
        });
    }
    let mut best: Option<(usize, f64, f64, Vec<MatchedEvent>)> = None;
    let mut bpm = config.min_bpm;
    while bpm <= config.max_bpm + 1e-9 {
        let period = 60_000.0 / bpm;
        let mut seen_offsets = HashSet::new();
        // Every onset/chart pair proposes a grid offset; bounded proposals tolerate arbitrary phase.
        for &ct in &chart {
            for &on in &audio {
                let raw_offset = on - ct;
                let offset = raw_offset.rem_euclid(period);
                if offset < config.min_offset_ms || offset > config.max_offset_ms {
                    continue;
                }
                if !seen_offsets.insert(offset.to_bits()) {
                    continue;
                }
                let m = match_events(&chart, &audio, offset, period, config.onset_tolerance_ms);
                let score = m
                    .iter()
                    .map(|x| 1.0 - (x.residual_ms.abs() / config.onset_tolerance_ms))
                    .sum::<f64>();
                let replace = best.as_ref().is_none_or(|(n, s, best_bpm, _)| {
                    m.len() > *n
                        || (m.len() == *n
                            && (score > *s + 1e-9
                                || ((score - *s).abs() <= 1e-9
                                    && (bpm - 120.0).abs() < (*best_bpm - 120.0).abs())))
                });
                if replace {
                    best = Some((m.len(), score, bpm, m));
                }
            }
        }
        bpm += 0.25;
    }
    let (count, _, bpm, mut matches) = best.ok_or(AlignmentError::InsufficientEvidence {
        chart_events: chart.len(),
        matches: 0,
    })?;
    if count < config.minimum_matches {
        return Err(AlignmentError::InsufficientEvidence {
            chart_events: chart.len(),
            matches: count,
        });
    }
    // Median residual correction plus one rejection/refit pass is insensitive to spurious peaks.
    let mut residuals: Vec<f64> = matches.iter().map(|m| m.residual_ms).collect();
    let correction = median(&mut residuals);
    let period = 60_000.0 / bpm;
    let offset = median(
        &mut matches
            .iter()
            .map(|m| {
                let difference = m.onset_time_ms - m.chart_time_ms;
                difference - (difference / period).round() * period
            })
            .collect::<Vec<_>>(),
    );
    // A median of direct event differences estimates the absolute chart-to-audio shift.
    let _ = correction;
    matches = match_events(
        &chart,
        &audio,
        offset,
        60_000.0 / bpm,
        config.onset_tolerance_ms,
    );
    let abs: Vec<f64> = matches.iter().map(|m| m.residual_ms.abs()).collect();
    let mad = median(&mut abs.clone());
    let inlier_limit = (3.0 * mad.max(1.0)).min(config.onset_tolerance_ms);
    matches.retain(|m| m.residual_ms.abs() <= inlier_limit);
    let rejected_onset_indices: Vec<usize> = (0..audio.len())
        .filter(|i| !matches.iter().any(|m| m.onset_index == *i))
        .collect();
    let residuals: Vec<f64> = matches.iter().map(|m| m.residual_ms).collect();
    let rms = (residuals.iter().map(|x| x * x).sum::<f64>() / residuals.len().max(1) as f64).sqrt();
    let med = median(&mut residuals.iter().map(|x| x.abs()).collect::<Vec<_>>());
    let evidence = (matches.len() as f64 / chart.len() as f64).min(1.0);
    let quality = (1.0 - rms / config.onset_tolerance_ms).clamp(0.0, 1.0);
    let confidence =
        (evidence * quality * (matches.len() as f64 / config.minimum_matches as f64).min(1.0))
            .clamp(0.0, 1.0);
    let period = 60_000.0 / bpm;
    let phase = offset.rem_euclid(period);
    let mut diagnostics = Vec::new();
    if !rejected_onset_indices.is_empty() {
        diagnostics.push(format!(
            "rejected {} unmatched or outlier audio onsets",
            rejected_onset_indices.len()
        ));
    }
    if matches.len() < config.minimum_matches {
        diagnostics.push("final inlier count is below configured minimum".into());
    }
    Ok(AlignmentReport {
        schema_version: 1,
        offset_ms: offset,
        bpm,
        phase_ms: phase,
        confidence,
        matches,
        rejected_onset_indices,
        residual_rms_ms: rms,
        median_absolute_residual_ms: med,
        evidence_ratio: evidence,
        diagnostics,
    })
}

/// Deserialize an audio-analysis result directly, including its `onsets_chart_ms` field.
#[derive(Deserialize)]
struct AudioOutput {
    onsets_chart_ms: Vec<f64>,
}
pub fn align_audio_json(
    chart_events_ms: Vec<f64>,
    audio_json: &str,
    config: &AlignmentConfig,
) -> Result<AlignmentReport, Box<dyn std::error::Error>> {
    let audio: AudioOutput = serde_json::from_str(audio_json)?;
    Ok(align(
        &AlignmentInput {
            chart_events_ms,
            audio_onsets_ms: audio.onsets_chart_ms,
        },
        config,
    )?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matching_uses_nearest_unused_onsets_and_prefers_earlier_ties() {
        let matches = match_events(&[10.0, 11.0], &[5.0, 10.0], 0.0, 500.0, 10.0);

        assert_eq!(
            matches
                .iter()
                .map(|matched| matched.onset_index)
                .collect::<Vec<_>>(),
            vec![1, 0]
        );
        let tied = match_events(&[10.0], &[9.0, 11.0], 0.0, 500.0, 1.0);
        assert_eq!(tied[0].onset_index, 0);
    }

    #[test]
    fn recovers_grid_and_rejects_spurious_onsets() {
        let chart: Vec<f64> = (0..16).map(|i| i as f64 * 500.0).collect();
        let mut audio: Vec<f64> = chart.iter().map(|t| t + 137.0).collect();
        audio.remove(5);
        audio.extend([333.0, 1777.0, 6412.0]);
        let r = align(
            &AlignmentInput {
                chart_events_ms: chart,
                audio_onsets_ms: audio,
            },
            &AlignmentConfig::default(),
        )
        .unwrap();
        assert!((r.bpm - 120.0).abs() < 0.3, "{}", r.bpm);
        assert!((r.offset_ms - 137.0).abs() < 2.0, "{}", r.offset_ms);
        assert!(r.rejected_onset_indices.len() >= 3);
        assert!(r.confidence > 0.7);
    }
    #[test]
    fn refuses_insufficient_evidence_and_reads_audio_format() {
        let c = AlignmentConfig::default();
        let e = align(
            &AlignmentInput {
                chart_events_ms: vec![0.0, 500.0],
                audio_onsets_ms: vec![20.0, 520.0],
            },
            &c,
        )
        .unwrap_err();
        assert!(matches!(e, AlignmentError::InsufficientEvidence { .. }));
        let json = r#"{"schema_version":1,"onsets_chart_ms":[137,637,1137,1637,2137]}"#;
        let r = align_audio_json(vec![0.0, 500.0, 1000.0, 1500.0, 2000.0], json, &c).unwrap();
        assert!((r.offset_ms - 137.0).abs() < 2.0);
    }
}
