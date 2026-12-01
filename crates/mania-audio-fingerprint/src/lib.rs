//! Bounded spectral landmarks for deterministic audio segment matching.
use serde::{Deserialize, Serialize};
use std::fmt;

pub const SCHEMA_VERSION: u16 = 1;
pub const MIN_SAMPLE_RATE: u32 = 8_000;
pub const MAX_SAMPLE_RATE: u32 = 192_000;
pub const MAX_INPUT_SAMPLES: usize = 100_000_000;
pub const MAX_LANDMARKS: usize = 250_000;
const MAX_WINDOW: usize = 8192;
const MAX_PEAKS_PER_FRAME: usize = 16;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FingerprintError {
    InvalidSampleRate,
    InvalidConfig(&'static str),
    InputLimit,
    FingerprintLimit,
    IncompatibleFormat,
}

impl fmt::Display for FingerprintError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidSampleRate => write!(f, "sample rate must be in 8000..=192000 Hz"),
            Self::InvalidConfig(message) => {
                write!(f, "invalid fingerprint configuration: {message}")
            }
            Self::InputLimit => write!(f, "PCM input exceeds sample limit"),
            Self::FingerprintLimit => write!(f, "fingerprint exceeds landmark limit"),
            Self::IncompatibleFormat => write!(f, "fingerprints use incompatible formats"),
        }
    }
}
impl std::error::Error for FingerprintError {}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct FingerprintConfig {
    pub window_size: usize,
    pub hop_size: usize,
    pub peaks_per_frame: usize,
    pub min_bin: u16,
    pub max_bin: u16,
    /// Target separation quantized in units of `hop_size`.
    pub pair_hops: u8,
}
impl Default for FingerprintConfig {
    fn default() -> Self {
        Self {
            window_size: 2048,
            hop_size: 512,
            peaks_per_frame: 8,
            min_bin: 2,
            max_bin: 900,
            pair_hops: 16,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct Landmark {
    pub time_hops: u32,
    pub low_bin: u16,
    pub high_bin: u16,
}

/// Version 1 uses little-endian canonical JSON, fixed config fields, and
/// integer landmark coordinates. Timing resolution is exactly `hop_size / sample_rate`.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct Fingerprint {
    pub schema_version: u16,
    pub sample_rate: u32,
    pub config: FingerprintConfig,
    pub duration_samples: u64,
    pub landmarks: Vec<Landmark>,
}

pub fn fingerprint(
    pcm: &[f32],
    sample_rate: u32,
    config: &FingerprintConfig,
) -> Result<Fingerprint, FingerprintError> {
    validate(sample_rate, config)?;
    if pcm.len() > MAX_INPUT_SAMPLES {
        return Err(FingerprintError::InputLimit);
    }
    let n = config.window_size;
    let mut real = vec![0.0_f64; n];
    let mut imag = vec![0.0_f64; n];
    let mut peaks_by_frame: Vec<Vec<u16>> = Vec::new();
    let mut start = 0usize;
    while start + n <= pcm.len() {
        for i in 0..n {
            let sample = if pcm[start + i].is_finite() {
                pcm[start + i].clamp(-1.0, 1.0) as f64
            } else {
                0.0
            };
            let hann = 0.5 - 0.5 * (std::f64::consts::TAU * i as f64 / (n - 1) as f64).cos();
            real[i] = sample * hann;
            imag[i] = 0.0;
        }
        fft(&mut real, &mut imag);
        let upper = usize::from(config.max_bin).min(n / 2 - 1);
        let lower = usize::from(config.min_bin).max(1);
        let mut peaks = Vec::new();
        if lower < upper {
            for bin in lower..=upper {
                let mag = real[bin].hypot(imag[bin]);
                if mag >= real[bin - 1].hypot(imag[bin - 1])
                    && mag > real[bin + 1].hypot(imag[bin + 1])
                    && mag > 1.0e-9
                {
                    peaks.push((bin as u16, mag));
                }
            }
        }
        peaks.sort_by(|a, b| b.1.total_cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        peaks.truncate(config.peaks_per_frame);
        peaks.sort_by_key(|p| p.0);
        peaks_by_frame.push(peaks.into_iter().map(|p| p.0).collect());
        start += config.hop_size;
    }
    let mut landmarks = Vec::new();
    for (frame, low_peaks) in peaks_by_frame.iter().enumerate() {
        let target = frame.saturating_add(usize::from(config.pair_hops));
        if target >= peaks_by_frame.len() {
            break;
        }
        for &low_bin in low_peaks {
            for &high_bin in &peaks_by_frame[target] {
                if low_bin != high_bin {
                    if landmarks.len() >= MAX_LANDMARKS {
                        return Err(FingerprintError::FingerprintLimit);
                    }
                    landmarks.push(Landmark {
                        time_hops: frame as u32,
                        low_bin,
                        high_bin,
                    });
                }
            }
        }
    }
    Ok(Fingerprint {
        schema_version: SCHEMA_VERSION,
        sample_rate,
        config: config.clone(),
        duration_samples: pcm.len() as u64,
        landmarks,
    })
}

pub fn serialize(fingerprint: &Fingerprint) -> Result<Vec<u8>, serde_json::Error> {
    serde_json::to_vec(fingerprint)
}
pub fn deserialize(bytes: &[u8]) -> Result<Fingerprint, serde_json::Error> {
    serde_json::from_slice(bytes)
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct OffsetHypothesis {
    pub offset_hops: i64,
    pub offset_seconds: f64,
    pub matches: u32,
    pub confidence: f64,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct MatchSummary {
    pub schema_version: u16,
    pub time_quantum_seconds: f64,
    pub shared_landmarks: u32,
    pub hypotheses: Vec<OffsetHypothesis>,
}

pub fn match_fingerprints(
    reference: &Fingerprint,
    query: &Fingerprint,
    max_hypotheses: usize,
) -> Result<MatchSummary, FingerprintError> {
    if reference.schema_version != SCHEMA_VERSION
        || query.schema_version != SCHEMA_VERSION
        || reference.sample_rate != query.sample_rate
        || reference.config != query.config
    {
        return Err(FingerprintError::IncompatibleFormat);
    }
    let mut counts: std::collections::BTreeMap<i64, u32> = std::collections::BTreeMap::new();
    let mut index: std::collections::BTreeMap<(u16, u16), Vec<u32>> =
        std::collections::BTreeMap::new();
    for landmark in &reference.landmarks {
        index
            .entry((landmark.low_bin, landmark.high_bin))
            .or_default()
            .push(landmark.time_hops);
    }
    for landmark in &query.landmarks {
        if let Some(times) = index.get(&(landmark.low_bin, landmark.high_bin)) {
            for &reference_time in times {
                *counts
                    .entry(i64::from(reference_time) - i64::from(landmark.time_hops))
                    .or_default() += 1;
            }
        }
    }
    let shared = counts.values().copied().sum();
    let mut ranked: Vec<_> = counts.into_iter().collect();
    ranked.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    ranked.truncate(max_hypotheses.min(64));
    let denom = query.landmarks.len().max(1) as f64;
    let hypotheses = ranked
        .into_iter()
        .map(|(hops, matches)| OffsetHypothesis {
            offset_hops: hops,
            offset_seconds: hops as f64 * reference.config.hop_size as f64
                / reference.sample_rate as f64,
            matches,
            confidence: f64::from(matches) / denom,
        })
        .collect();
    Ok(MatchSummary {
        schema_version: SCHEMA_VERSION,
        time_quantum_seconds: reference.config.hop_size as f64 / reference.sample_rate as f64,
        shared_landmarks: shared,
        hypotheses,
    })
}

fn validate(sample_rate: u32, config: &FingerprintConfig) -> Result<(), FingerprintError> {
    if !(MIN_SAMPLE_RATE..=MAX_SAMPLE_RATE).contains(&sample_rate) {
        return Err(FingerprintError::InvalidSampleRate);
    }
    if config.window_size < 64
        || config.window_size > MAX_WINDOW
        || !config.window_size.is_power_of_two()
    {
        return Err(FingerprintError::InvalidConfig(
            "window_size must be a power of two in 64..=8192",
        ));
    }
    if config.hop_size == 0
        || config.hop_size > config.window_size
        || config.peaks_per_frame == 0
        || config.peaks_per_frame > MAX_PEAKS_PER_FRAME
        || config.min_bin == 0
        || config.max_bin <= config.min_bin
        || config.max_bin as usize >= config.window_size / 2
        || config.pair_hops == 0
    {
        return Err(FingerprintError::InvalidConfig(
            "invalid hop, peak, frequency-bin, or pair-distance bound",
        ));
    }
    Ok(())
}

fn fft(real: &mut [f64], imag: &mut [f64]) {
    let n = real.len();
    let mut j = 0;
    for i in 1..n {
        let mut bit = n >> 1;
        while j & bit != 0 {
            j ^= bit;
            bit >>= 1;
        }
        j ^= bit;
        if i < j {
            real.swap(i, j);
            imag.swap(i, j);
        }
    }
    let mut len = 2;
    while len <= n {
        let angle = -std::f64::consts::TAU / len as f64;
        let (sin, cos) = angle.sin_cos();
        for base in (0..n).step_by(len) {
            let (mut wr, mut wi) = (1.0, 0.0);
            for k in 0..len / 2 {
                let even = base + k;
                let odd = even + len / 2;
                let tr = wr * real[odd] - wi * imag[odd];
                let ti = wr * imag[odd] + wi * real[odd];
                real[odd] = real[even] - tr;
                imag[odd] = imag[even] - ti;
                real[even] += tr;
                imag[even] += ti;
                (wr, wi) = (wr * cos - wi * sin, wr * sin + wi * cos);
            }
        }
        len *= 2;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn signal(rate: u32, seconds: usize, shift: usize) -> Vec<f32> {
        (0..rate as usize * seconds)
            .map(|i| {
                let t = i.saturating_sub(shift) as f64 / rate as f64;
                if i < shift {
                    0.0
                } else {
                    let section = (t * 3.0) as u32;
                    let f1 = 220.0 + (section % 7) as f64 * 67.0;
                    let f2 = 701.0 + (section % 5) as f64 * 113.0;
                    ((2.0 * std::f64::consts::PI * f1 * t).sin() * 0.6
                        + (2.0 * std::f64::consts::PI * f2 * t).sin() * 0.3)
                        as f32
                }
            })
            .collect()
    }

    #[test]
    fn deterministic_format_and_shifted_match() {
        let rate = 16_000;
        let config = FingerprintConfig {
            window_size: 1024,
            hop_size: 256,
            min_bin: 2,
            max_bin: 400,
            ..FingerprintConfig::default()
        };
        let source = signal(rate, 4, 0);
        let shifted = signal(rate, 5, rate as usize / 2);
        let a = fingerprint(&source, rate, &config).unwrap();
        let b = fingerprint(&source, rate, &config).unwrap();
        assert_eq!(serialize(&a).unwrap(), serialize(&b).unwrap());
        let q = fingerprint(&shifted, rate, &config).unwrap();
        let matched = match_fingerprints(&a, &q, 8).unwrap();
        assert!(matched
            .hypotheses
            .iter()
            .any(|h| (h.offset_seconds.abs() - 0.5).abs() <= matched.time_quantum_seconds));
    }

    #[test]
    fn rejects_out_of_range_rate() {
        assert_eq!(
            fingerprint(&[0.0], 7_999, &FingerprintConfig::default()).unwrap_err(),
            FingerprintError::InvalidSampleRate
        );
    }
}
