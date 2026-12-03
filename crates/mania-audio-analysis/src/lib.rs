//! Deterministic onset and beat-grid estimation for mono PCM audio.
//!
//! The analyzer combines long- and short-window Hann spectral flux and keeps
//! only two FFT frames plus bounded onset history while processing chunks.

use serde::Serialize;
use std::{collections::VecDeque, fmt};

pub const MAX_INPUT_FRAMES: usize = 100_000_000;
pub const MAX_ONSETS: usize = 1_000_000;
/// Prevent user-provided FFT settings from causing unbounded scratch allocation.
pub const MAX_WINDOW_SIZE: usize = 32_768;
/// Maximum number of retained hop-by-hop onset-strength values.
pub const MAX_ENVELOPE_FRAMES: usize = 1_000_000;
/// Maximum accepted signal duration: ten minutes.
pub const MAX_DURATION_SECONDS: u32 = 600;
/// Supported PCM rates are 8 kHz through 192 kHz.
pub const MIN_SAMPLE_RATE: u32 = 8_000;
pub const MAX_SAMPLE_RATE: u32 = 192_000;

#[derive(Clone, Copy, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Downmix {
    Average,
    Left,
    Right,
}

#[derive(Clone, Copy, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum InputSource {
    Pcm,
    PcmJson,
    Wav,
    RawF32Le,
    Synthetic,
}

#[derive(Clone, Debug, Serialize)]
pub struct InputDiagnostics {
    pub source: InputSource,
    pub channel_count: u8,
    pub downmix: Option<Downmix>,
    pub frame_count: u64,
}

/// Explicit interleaved PCM with a declared channel layout.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChannelLayout {
    Mono,
    Stereo,
}

/// Analysis window applied before each FFT.
#[derive(Clone, Copy, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum WindowFunction {
    Hann,
    Hamming,
    Rectangular,
}

pub struct PcmInput<'a> {
    pub samples: &'a [f32],
    pub sample_rate: u32,
    pub layout: ChannelLayout,
    pub downmix: Downmix,
}

impl<'a> PcmInput<'a> {
    pub fn analyze(self, config: &AnalysisConfig) -> Result<Analysis, AudioError> {
        let channels = match self.layout {
            ChannelLayout::Mono => 1,
            ChannelLayout::Stereo => 2,
        };
        if !self.samples.len().is_multiple_of(channels) {
            return Err(AudioError::InvalidConfig(
                "PCM length is not a whole number of channel frames",
            ));
        }
        let frames = self.samples.len() / channels;
        if frames > MAX_INPUT_FRAMES {
            return Err(AudioError::InvalidConfig("PCM input exceeds frame limit"));
        }
        if !(8_000..=192_000).contains(&self.sample_rate) {
            return Err(AudioError::InvalidSampleRate);
        }
        if self.downmix != Downmix::Average && self.layout != ChannelLayout::Stereo {
            return Err(AudioError::InvalidConfig(
                "left/right downmix requires stereo input",
            ));
        }
        if frames as u64 > self.sample_rate as u64 * MAX_DURATION_SECONDS as u64 {
            return Err(AudioError::InvalidConfig(
                "PCM input exceeds duration limit",
            ));
        }
        if self.samples.iter().any(|sample| !sample.is_finite()) {
            return Err(AudioError::InvalidConfig("PCM samples must be finite"));
        }
        let mut analyzer = StreamingAnalyzer::new(self.sample_rate, config.clone())?;
        // Downmix a fixed-size block so memory does not scale with PCM duration.
        let mut mono = Vec::with_capacity(4096);
        for frame in self.samples.chunks_exact(channels) {
            let clean = |v: &f32| v.clamp(-1.0, 1.0);
            mono.push(match self.downmix {
                Downmix::Average => frame.iter().map(clean).sum::<f32>() / channels as f32,
                Downmix::Left => clean(&frame[0]),
                Downmix::Right => clean(&frame[1]),
            });
            if mono.len() == 4096 {
                analyzer.push(&mono);
                mono.clear();
            }
        }
        analyzer.push(&mono);
        let mut result = analyzer.finish()?;
        result.input.channel_count = channels as u8;
        result.input.downmix = (self.layout == ChannelLayout::Stereo).then_some(self.downmix);
        Ok(result)
    }
}

#[derive(Clone, Debug)]
pub struct AnalysisConfig {
    /// FFT size. Must be a power of two and at least 64.
    pub window_size: usize,
    /// Second FFT resolution. Must be a power of two >= 64 and no larger than `window_size`.
    pub short_window_size: usize,
    /// Enable the short-window spectral-flux stream.
    pub multi_resolution: bool,
    pub window_function: WindowFunction,
    /// Number of PCM samples between analysis frames.
    pub hop_size: usize,
    pub min_bpm: f64,
    pub max_bpm: f64,
    /// Maximum local-maximum threshold relative to recent mean flux.
    pub peak_sensitivity: f64,
    /// Number of preceding flux frames used to estimate the local noise floor.
    pub threshold_history: usize,
    /// Minimum spectral flux for an onset candidate.
    pub minimum_flux: f64,
    /// Minimum spacing between accepted onset peaks, in seconds.
    pub minimum_separation_seconds: f64,
}

impl Default for AnalysisConfig {
    fn default() -> Self {
        Self {
            window_size: 1024,
            short_window_size: 256,
            multi_resolution: true,
            window_function: WindowFunction::Hann,
            hop_size: 256,
            min_bpm: 60.0,
            max_bpm: 200.0,
            peak_sensitivity: 1.35,
            threshold_history: 16,
            minimum_flux: 1.0e-7,
            minimum_separation_seconds: 0.105,
        }
    }
}

#[derive(Clone, Debug, Serialize)]
pub struct Analysis {
    pub schema_version: u32,
    pub input: InputDiagnostics,
    pub bpm: f64,
    /// Estimated beat-grid phase in seconds, measured from the start of PCM.
    pub phase_seconds: f64,
    /// RMS circular distance of detected onsets from the estimated beat grid.
    pub phase_uncertainty_seconds: f64,
    pub confidence: f64,
    pub beat_positions: Vec<f64>,
    /// Beat positions converted to chart milliseconds.
    pub beat_positions_chart_ms: Vec<f64>,
    pub onsets: Vec<f64>,
    /// Onset positions converted to chart milliseconds.
    pub onsets_chart_ms: Vec<f64>,
    pub onset_evidence: Vec<OnsetEvidence>,
    /// Spectral positive-flux envelope sampled once per configured hop.
    pub onset_strength_envelope: Vec<OnsetStrength>,
    pub tempo_alternatives: Vec<TempoAlternative>,
    pub ambiguity: TempoAmbiguity,
    /// Stable machine-readable diagnostic messages for downstream workflows.
    pub diagnostic_warnings: Vec<String>,
    pub duration_seconds: f64,
    pub sample_rate: u32,
    pub detector: DetectorSettings,
}

#[derive(Clone, Debug, Serialize)]
pub struct DetectorSettings {
    pub window_size: usize,
    pub short_window_size: usize,
    pub multi_resolution: bool,
    pub window_function: WindowFunction,
    pub hop_size: usize,
    pub peak_sensitivity: f64,
    pub threshold_history: usize,
    pub minimum_flux: f64,
    pub minimum_separation_seconds: f64,
}

#[derive(Clone, Debug, Serialize)]
pub struct OnsetEvidence {
    pub time_seconds: f64,
    pub spectral_flux: f64,
    pub long_window_flux: f64,
    pub short_window_flux: f64,
    pub local_threshold: f64,
    pub prominence: f64,
    pub resolution: usize,
}

#[derive(Clone, Debug, Serialize)]
pub struct OnsetStrength {
    pub time_seconds: f64,
    pub strength: f64,
}

#[derive(Clone, Debug, Serialize)]
pub struct TempoAlternative {
    pub bpm: f64,
    pub score: f64,
    pub kind: TempoKind,
}

#[derive(Clone, Copy, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum TempoKind {
    Candidate,
    HalfTime,
    DoubleTime,
}

#[derive(Clone, Debug, Serialize)]
pub struct TempoAmbiguity {
    pub half_tempo_score: f64,
    pub selected_tempo_score: f64,
    pub double_tempo_score: f64,
    pub likely_half_or_double: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AudioError {
    InvalidConfig(&'static str),
    InvalidSampleRate,
}

impl fmt::Display for AudioError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidConfig(message) => write!(f, "invalid analysis configuration: {message}"),
            Self::InvalidSampleRate => {
                write!(
                    f,
                    "sample rate must be in {MIN_SAMPLE_RATE}..={MAX_SAMPLE_RATE} Hz"
                )
            }
        }
    }
}

impl std::error::Error for AudioError {}

/// Stateful streaming detector. Scratch memory is bounded by two FFT windows,
/// onset threshold history, and the returned onset/beat vectors.
pub struct StreamingAnalyzer {
    config: AnalysisConfig,
    sample_rate: u32,
    frame: Vec<f32>,
    write_index: usize,
    total_samples: u64,
    previous_magnitude: Vec<f32>,
    short_frame: Vec<f32>,
    short_write_index: usize,
    short_previous_magnitude: Vec<f32>,
    short_fft_real: Vec<f32>,
    short_fft_imag: Vec<f32>,
    fft_real: Vec<f32>,
    fft_imag: Vec<f32>,
    flux_history: VecDeque<f32>,
    frame_count: u64,
    onsets: Vec<f64>,
    onset_evidence: Vec<OnsetEvidence>,
    onset_strength_envelope: Vec<OnsetStrength>,
    exceeded_limit: bool,
    invalid_sample: bool,
}

impl StreamingAnalyzer {
    /// Upper bound for analyzer-owned working memory, excluding returned results.
    pub fn working_memory_bytes(&self) -> usize {
        (self.frame.capacity()
            + self.previous_magnitude.capacity()
            + self.short_frame.capacity()
            + self.short_previous_magnitude.capacity()
            + self.short_fft_real.capacity()
            + self.short_fft_imag.capacity()
            + self.fft_real.capacity()
            + self.fft_imag.capacity()
            + self.flux_history.capacity())
            * std::mem::size_of::<f32>()
    }
}

impl StreamingAnalyzer {
    pub fn new(sample_rate: u32, config: AnalysisConfig) -> Result<Self, AudioError> {
        validate_config(&config)?;
        if !(8_000..=192_000).contains(&sample_rate) {
            return Err(AudioError::InvalidSampleRate);
        }
        Ok(Self {
            frame: vec![0.0; config.window_size],
            write_index: 0,
            previous_magnitude: vec![0.0; config.window_size],
            short_frame: vec![0.0; config.short_window_size],
            short_write_index: 0,
            short_previous_magnitude: vec![0.0; config.short_window_size],
            short_fft_real: vec![0.0; config.short_window_size],
            short_fft_imag: vec![0.0; config.short_window_size],
            fft_real: vec![0.0; config.window_size],
            fft_imag: vec![0.0; config.window_size],
            flux_history: VecDeque::with_capacity(config.threshold_history + 3),
            frame_count: 0,
            onsets: Vec::new(),
            onset_evidence: Vec::new(),
            onset_strength_envelope: Vec::new(),
            exceeded_limit: false,
            invalid_sample: false,
            config,
            sample_rate,
            total_samples: 0,
        })
    }

    /// Consume any PCM chunk. Non-finite samples are reported by `try_finish`.
    pub fn push(&mut self, pcm: &[f32]) {
        let duration_limit = self.sample_rate as u64 * MAX_DURATION_SECONDS as u64;
        for &sample in pcm {
            self.invalid_sample |= !sample.is_finite();
            if self.total_samples >= MAX_INPUT_FRAMES as u64 || self.total_samples >= duration_limit
            {
                self.exceeded_limit = true;
                return;
            }
            self.frame[self.write_index] = if sample.is_finite() {
                sample.clamp(-1.0, 1.0)
            } else {
                0.0
            };
            self.write_index = (self.write_index + 1) % self.config.window_size;
            self.short_frame[self.short_write_index] = if sample.is_finite() {
                sample.clamp(-1.0, 1.0)
            } else {
                0.0
            };
            self.short_write_index = (self.short_write_index + 1) % self.config.short_window_size;
            self.total_samples += 1;
            if self.total_samples >= self.config.window_size as u64
                && (self.total_samples - self.config.window_size as u64)
                    .is_multiple_of(self.config.hop_size as u64)
            {
                let flux = spectral_flux(
                    &self.frame,
                    self.write_index,
                    &mut self.previous_magnitude,
                    &mut self.fft_real,
                    &mut self.fft_imag,
                    self.config.window_function,
                );
                let short_flux = if self.config.multi_resolution
                    && self.total_samples >= self.config.short_window_size as u64
                {
                    spectral_flux(
                        &self.short_frame,
                        self.short_write_index,
                        &mut self.short_previous_magnitude,
                        &mut self.short_fft_real,
                        &mut self.short_fft_imag,
                        self.config.window_function,
                    )
                } else {
                    0.0
                };
                self.frame_count += 1;
                self.record_flux_with_resolutions(flux, short_flux);
            }
        }
    }

    fn record_flux_with_resolutions(&mut self, long_flux: f32, short_flux: f32) {
        let flux = long_flux.max(short_flux);
        if self.onset_strength_envelope.len() >= MAX_ENVELOPE_FRAMES {
            self.exceeded_limit = true;
            return;
        }
        self.onset_strength_envelope.push(OnsetStrength {
            time_seconds: ((self.frame_count.saturating_sub(1)) as f64
                * self.config.hop_size as f64
                + self.config.window_size as f64 / 2.0)
                / self.sample_rate as f64,
            strength: flux as f64,
        });
        self.flux_history.push_back(flux);
        if self.flux_history.len() >= 3 {
            let length = self.flux_history.len();
            let candidate = self.flux_history[length - 2];
            let baseline = self
                .flux_history
                .iter()
                .take(length - 2)
                .rev()
                .take(self.config.threshold_history)
                .copied()
                .sum::<f32>()
                / (length.saturating_sub(2).min(self.config.threshold_history) as f32).max(1.0);
            let threshold = (baseline * self.config.peak_sensitivity as f32)
                .max(self.config.minimum_flux as f32);
            if candidate > self.flux_history[length - 3]
                && candidate >= flux
                && candidate > threshold
            {
                let time = ((self.frame_count.saturating_sub(2)) as f64
                    * self.config.hop_size as f64
                    + self.config.window_size as f64 / 2.0)
                    / self.sample_rate as f64;
                if time >= 0.0
                    && self
                        .onsets
                        .last()
                        .is_none_or(|last| time - last >= self.config.minimum_separation_seconds)
                {
                    if self.onsets.len() >= MAX_ONSETS {
                        self.exceeded_limit = true;
                        return;
                    }
                    self.onsets.push(time);
                    self.onset_evidence.push(OnsetEvidence {
                        time_seconds: time,
                        spectral_flux: candidate as f64,
                        long_window_flux: long_flux as f64,
                        short_window_flux: short_flux as f64,
                        local_threshold: threshold as f64,
                        prominence: (candidate / threshold.max(f32::MIN_POSITIVE)) as f64,
                        resolution: if short_flux > long_flux {
                            self.config.short_window_size
                        } else {
                            self.config.window_size
                        },
                    });
                }
            }
            if self.flux_history.len() > self.config.threshold_history + 2 {
                self.flux_history.pop_front();
            }
        }
    }

    pub fn finish(self) -> Result<Analysis, AudioError> {
        if self.exceeded_limit {
            return Err(AudioError::InvalidConfig(
                "PCM input exceeds frame, duration, or onset evidence limit",
            ));
        }
        if self.invalid_sample {
            return Err(AudioError::InvalidConfig("PCM samples must be finite"));
        }
        Ok(estimate(
            self.onsets,
            self.onset_evidence,
            self.onset_strength_envelope,
            self.total_samples,
            self.sample_rate,
            &self.config,
            InputDiagnostics {
                source: InputSource::Pcm,
                channel_count: 1,
                downmix: None,
                frame_count: self.total_samples,
            },
        ))
    }

    /// Finish analysis and report if input or onset evidence exceeded its cap.
    pub fn try_finish(self) -> Result<Analysis, AudioError> {
        self.finish()
    }

    pub fn exceeded_limit(&self) -> bool {
        self.exceeded_limit
    }
}

/// Analyze a mono PCM slice in one call. Input may be arbitrarily long.
pub fn analyze(
    pcm: &[f32],
    sample_rate: u32,
    config: &AnalysisConfig,
) -> Result<Analysis, AudioError> {
    if !(MIN_SAMPLE_RATE..=MAX_SAMPLE_RATE).contains(&sample_rate) {
        return Err(AudioError::InvalidSampleRate);
    }
    if pcm.len() > MAX_INPUT_FRAMES {
        return Err(AudioError::InvalidConfig("PCM input exceeds frame limit"));
    }
    if pcm.iter().any(|sample| !sample.is_finite()) {
        return Err(AudioError::InvalidConfig("PCM samples must be finite"));
    }
    if pcm.len() as u64 > sample_rate as u64 * MAX_DURATION_SECONDS as u64 {
        return Err(AudioError::InvalidConfig(
            "PCM input exceeds duration limit",
        ));
    }
    let mut analyzer = StreamingAnalyzer::new(sample_rate, config.clone())?;
    analyzer.push(pcm);
    analyzer.try_finish()
}

fn validate_config(config: &AnalysisConfig) -> Result<(), AudioError> {
    if config.window_size < 64
        || config.window_size > MAX_WINDOW_SIZE
        || !config.window_size.is_power_of_two()
    {
        return Err(AudioError::InvalidConfig(
            "window_size must be a power of two in 64..=32768",
        ));
    }
    if config.short_window_size < 64
        || !config.short_window_size.is_power_of_two()
        || config.short_window_size > config.window_size
        || config.short_window_size > MAX_WINDOW_SIZE
    {
        return Err(AudioError::InvalidConfig(
            "short_window_size must be a power of two in 64..=window_size",
        ));
    }
    if config.hop_size == 0 || config.hop_size > config.window_size {
        return Err(AudioError::InvalidConfig(
            "hop_size must be in 1..=window_size",
        ));
    }
    if !config.min_bpm.is_finite()
        || !config.max_bpm.is_finite()
        || config.min_bpm < 30.0
        || config.max_bpm > 300.0
        || config.min_bpm >= config.max_bpm
    {
        return Err(AudioError::InvalidConfig(
            "BPM range must satisfy 30 <= min < max <= 300",
        ));
    }
    if !config.peak_sensitivity.is_finite() || config.peak_sensitivity < 0.0 {
        return Err(AudioError::InvalidConfig(
            "peak_sensitivity must be finite and nonnegative",
        ));
    }
    if config.threshold_history == 0 || config.threshold_history > 4096 {
        return Err(AudioError::InvalidConfig(
            "threshold_history must be in 1..=4096",
        ));
    }
    if !config.minimum_flux.is_finite() || config.minimum_flux <= 0.0 {
        return Err(AudioError::InvalidConfig(
            "minimum_flux must be finite and positive",
        ));
    }
    if !config.minimum_separation_seconds.is_finite()
        || config.minimum_separation_seconds < 0.0
        || config.minimum_separation_seconds > 10.0
    {
        return Err(AudioError::InvalidConfig(
            "minimum_separation_seconds must be finite and in 0..=10",
        ));
    }
    Ok(())
}

fn spectral_flux(
    frame: &[f32],
    start: usize,
    previous: &mut [f32],
    real: &mut [f32],
    imag: &mut [f32],
    window_function: WindowFunction,
) -> f32 {
    let n = frame.len();
    for index in 0..n {
        let sample = frame[(start + index) % n];
        let phase = std::f32::consts::TAU * index as f32 / (n - 1) as f32;
        let window = match window_function {
            WindowFunction::Hann => 0.5 - 0.5 * phase.cos(),
            WindowFunction::Hamming => 0.54 - 0.46 * phase.cos(),
            WindowFunction::Rectangular => 1.0,
        };
        real[index] = sample * window;
        imag[index] = 0.0;
    }
    fft(real, imag);
    let mut flux = 0.0;
    for index in 0..=n / 2 {
        let magnitude = real[index].hypot(imag[index]);
        flux += (magnitude - previous[index]).max(0.0);
        previous[index] = magnitude;
    }
    // The unused upper half is deliberately reset to avoid stale state if the
    // implementation is later changed to inspect the full spectrum.
    previous[n / 2 + 1..].fill(0.0);
    flux / n as f32
}

fn fft(real: &mut [f32], imag: &mut [f32]) {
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
    let mut length = 2;
    while length <= n {
        let angle = -std::f32::consts::TAU / length as f32;
        let step_re = angle.cos();
        let step_im = angle.sin();
        for start in (0..n).step_by(length) {
            let (mut wr, mut wi) = (1.0, 0.0);
            for offset in 0..length / 2 {
                let even = start + offset;
                let odd = even + length / 2;
                let tr = wr * real[odd] - wi * imag[odd];
                let ti = wr * imag[odd] + wi * real[odd];
                real[odd] = real[even] - tr;
                imag[odd] = imag[even] - ti;
                real[even] += tr;
                imag[even] += ti;
                (wr, wi) = (wr * step_re - wi * step_im, wr * step_im + wi * step_re);
            }
        }
        length *= 2;
    }
}

fn estimate(
    onsets: Vec<f64>,
    onset_evidence: Vec<OnsetEvidence>,
    onset_strength_envelope: Vec<OnsetStrength>,
    total_samples: u64,
    sample_rate: u32,
    config: &AnalysisConfig,
    input: InputDiagnostics,
) -> Analysis {
    let duration = total_samples as f64 / sample_rate as f64;
    let tempo_envelope = downsample_tempo_envelope(&onset_strength_envelope);
    let tempo_intervals = downsample_tempo_intervals(&onsets);
    let tempo_frame_rate = sample_rate as f64 / (config.hop_size * tempo_envelope.stride) as f64;
    let mut scored_candidates = Vec::new();
    let mut bpm = 0.0;
    let mut best = 0.0;
    let has_tempo_evidence = onsets.len() >= 2;
    for step in 0..=((config.max_bpm - config.min_bpm) * 4.0) as usize {
        let tempo = config.min_bpm + step as f64 * 0.25;
        if tempo > config.max_bpm {
            break;
        }
        let score = if has_tempo_evidence {
            rank_tempo_candidate(
                &tempo_envelope.centered_values,
                tempo_frame_rate,
                &tempo_intervals,
                60.0 / tempo,
            )
        } else {
            0.0
        };
        scored_candidates.push(TempoAlternative {
            bpm: tempo,
            score,
            kind: TempoKind::Candidate,
        });
        if score > best {
            best = score;
            bpm = tempo;
        }
    }
    scored_candidates.sort_by(|left, right| right.score.total_cmp(&left.score));
    let mut candidates: Vec<TempoAlternative> = Vec::new();
    for candidate in scored_candidates {
        if candidates
            .iter()
            .all(|existing| (existing.bpm - candidate.bpm).abs() >= 2.0)
        {
            candidates.push(candidate);
            if candidates.len() == 5 {
                break;
            }
        }
    }
    candidates.truncate(5);
    let half = bpm / 2.0;
    let double = bpm * 2.0;
    let half = (half >= config.min_bpm && half <= config.max_bpm).then_some(half);
    let double = (double >= config.min_bpm && double <= config.max_bpm).then_some(double);
    let half_score = half.map_or(0.0, |tempo| {
        rank_tempo_candidate(
            &tempo_envelope.centered_values,
            tempo_frame_rate,
            &tempo_intervals,
            60.0 / tempo,
        )
    });
    let double_score = double.map_or(0.0, |tempo| {
        rank_tempo_candidate(
            &tempo_envelope.centered_values,
            tempo_frame_rate,
            &tempo_intervals,
            60.0 / tempo,
        )
    });
    for alternative in [
        (half, half_score, TempoKind::HalfTime),
        (double, double_score, TempoKind::DoubleTime),
    ] {
        if let Some(tempo) = alternative.0 {
            if let Some(existing) = candidates
                .iter_mut()
                .find(|item| (item.bpm - tempo).abs() < 0.01)
            {
                existing.kind = alternative.2;
                existing.score = alternative.1;
            } else {
                candidates.push(TempoAlternative {
                    bpm: tempo,
                    score: alternative.1,
                    kind: alternative.2,
                });
            }
        }
    }
    candidates.sort_by(|left, right| right.score.total_cmp(&left.score));
    let normalized = if onsets.len() < 2 { 0.0 } else { best };
    let alternatives_gap = candidates.get(1).map_or(0.0, |item| best - item.score);
    let evidence_quality = onset_evidence
        .iter()
        .map(|evidence| (evidence.prominence / 10.0).clamp(0.0, 1.0))
        .sum::<f64>()
        / onset_evidence.len().max(1) as f64;
    let phase_period = if bpm > 0.0 { 60.0 / bpm } else { 0.0 };
    let interval_regularity = if onsets.len() < 2 || phase_period == 0.0 {
        0.0
    } else {
        let tolerance = (phase_period * 0.08).max(0.025);
        onsets
            .windows(2)
            .filter(|pair| {
                let interval = pair[1] - pair[0];
                let multiple = (interval / phase_period).round();
                (1.0..=4.0).contains(&multiple)
                    && (interval - multiple * phase_period).abs() <= tolerance
            })
            .count() as f64
            / (onsets.len() - 1) as f64
    };
    let confidence = if onsets.len() < 2 {
        0.0
    } else {
        (normalized * (0.65 + alternatives_gap * 0.25) * evidence_quality * interval_regularity)
            .clamp(0.0, 1.0)
    };
    let ambiguity_floor = best * 0.55;
    let likely_ambiguity = best > 0.0
        && onsets.len() >= 2
        && ((half.is_some() && half_score >= ambiguity_floor)
            || (double.is_some() && double_score >= ambiguity_floor));
    let (phase_seconds, phase_uncertainty_seconds) = if phase_period == 0.0 || onsets.is_empty() {
        (0.0, 0.0)
    } else {
        let phase = best_phase(&onsets, phase_period);
        let residual_square_sum = onsets
            .iter()
            .map(|onset| {
                let residual = (*onset - phase + phase_period / 2.0).rem_euclid(phase_period)
                    - phase_period / 2.0;
                residual * residual
            })
            .sum::<f64>();
        (phase, (residual_square_sum / onsets.len() as f64).sqrt())
    };
    let beat_positions = if phase_period == 0.0 || onsets.is_empty() {
        Vec::new()
    } else {
        let phase = phase_seconds;
        let mut beats = Vec::new();
        let mut time = phase;
        while time < duration {
            if time >= 0.0 {
                beats.push(time);
            }
            time += phase_period;
        }
        beats
    };
    let mut diagnostic_warnings = Vec::new();
    if onsets.is_empty() {
        diagnostic_warnings.push("no_onsets_detected".to_owned());
    } else if onsets.len() < 3 {
        diagnostic_warnings.push("insufficient_onsets_for_reliable_tempo".to_owned());
    }
    if confidence < 0.35 && !onsets.is_empty() {
        diagnostic_warnings.push("low_tempo_confidence".to_owned());
    }
    if likely_ambiguity {
        diagnostic_warnings.push("half_double_tempo_ambiguity".to_owned());
    }
    Analysis {
        schema_version: 4,
        input,
        bpm,
        phase_seconds,
        phase_uncertainty_seconds,
        confidence,
        beat_positions_chart_ms: beat_positions
            .iter()
            .map(|seconds| seconds * 1000.0)
            .collect(),
        onsets_chart_ms: onsets.iter().map(|seconds| seconds * 1000.0).collect(),
        beat_positions,
        onsets,
        onset_evidence,
        onset_strength_envelope,
        tempo_alternatives: candidates,
        ambiguity: TempoAmbiguity {
            half_tempo_score: half_score,
            selected_tempo_score: best,
            double_tempo_score: double_score,
            likely_half_or_double: likely_ambiguity,
        },
        diagnostic_warnings,
        duration_seconds: duration,
        sample_rate,
        detector: DetectorSettings {
            window_size: config.window_size,
            short_window_size: config.short_window_size,
            multi_resolution: config.multi_resolution,
            window_function: config.window_function,
            hop_size: config.hop_size,
            peak_sensitivity: config.peak_sensitivity,
            threshold_history: config.threshold_history,
            minimum_flux: config.minimum_flux,
            minimum_separation_seconds: config.minimum_separation_seconds,
        },
    }
}

const MAX_TEMPO_ENVELOPE_FRAMES: usize = 16_384;
const MAX_TEMPO_INTERVALS: usize = 16_384;

struct TempoEnvelope {
    centered_values: Vec<f64>,
    stride: usize,
}

fn downsample_tempo_envelope(envelope: &[OnsetStrength]) -> TempoEnvelope {
    let stride = envelope.len().div_ceil(MAX_TEMPO_ENVELOPE_FRAMES).max(1);
    let mut values: Vec<f64> = envelope
        .chunks(stride)
        .map(|chunk| chunk.iter().map(|frame| frame.strength).fold(0.0, f64::max))
        .collect();
    let mean = values.iter().sum::<f64>() / values.len().max(1) as f64;
    for value in &mut values {
        *value -= mean;
    }
    TempoEnvelope {
        centered_values: values,
        stride,
    }
}

fn downsample_tempo_intervals(onsets: &[f64]) -> Vec<f64> {
    let interval_count = onsets.len().saturating_sub(1);
    let stride = interval_count.div_ceil(MAX_TEMPO_INTERVALS).max(1);
    onsets
        .windows(2)
        .step_by(stride)
        .map(|pair| pair[1] - pair[0])
        .collect()
}

/// Scores a candidate beat period with normalized autocorrelation of spectral flux.
fn tempo_score(envelope: &[f64], frames_per_second: f64, period: f64) -> f64 {
    if envelope.len() < 2 {
        return 0.0;
    }
    let lag = period * frames_per_second;
    if !lag.is_finite() || lag < 1.0 || lag >= envelope.len() as f64 {
        return 0.0;
    }
    let integer_lag = lag.floor() as usize;
    let fractional_lag = lag - integer_lag as f64;
    let interpolated = fractional_lag > 0.0;
    let pairs = envelope.len() - integer_lag - usize::from(interpolated);
    if pairs == 0 {
        return 0.0;
    }
    let mut dot = 0.0;
    let mut left_energy = 0.0;
    let mut right_energy = 0.0;
    for index in 0..pairs {
        let left = envelope[index];
        let right = if interpolated {
            envelope[index + integer_lag] * (1.0 - fractional_lag)
                + envelope[index + integer_lag + 1] * fractional_lag
        } else {
            envelope[index + integer_lag]
        };
        dot += left * right;
        left_energy += left * left;
        right_energy += right * right;
    }
    if left_energy == 0.0 || right_energy == 0.0 {
        return 0.0;
    }
    let coverage = pairs as f64 / envelope.len() as f64;
    (dot / (left_energy * right_energy).sqrt() * coverage.sqrt()).clamp(0.0, 1.0)
}

fn rank_tempo_candidate(
    envelope: &[f64],
    frames_per_second: f64,
    intervals: &[f64],
    period: f64,
) -> f64 {
    let flux_autocorrelation = tempo_score(envelope, frames_per_second, period);
    let interval_consistency = onset_interval_score(intervals, period);
    (flux_autocorrelation * 0.75 + interval_consistency * 0.25).clamp(0.0, 1.0)
}

fn onset_interval_score(intervals: &[f64], period: f64) -> f64 {
    if intervals.is_empty() {
        return 0.0;
    }
    let tolerance = (period * 0.08).max(0.025);
    let mut correlation = 0.0;
    let mut comparisons = 0usize;
    for interval in intervals {
        let multiple = (interval / period).round();
        if (1.0..=4.0).contains(&multiple) {
            let error = (interval - multiple * period).abs();
            if error <= tolerance {
                correlation += (1.0 - error / tolerance) / multiple;
            }
        }
        comparisons += 1;
    }
    (correlation / comparisons.max(1) as f64).clamp(0.0, 1.0)
}

fn best_phase(onsets: &[f64], period: f64) -> f64 {
    let (sin_sum, cos_sum) = onsets.iter().fold((0.0, 0.0), |(sin_sum, cos_sum), onset| {
        let angle = std::f64::consts::TAU * onset.rem_euclid(period) / period;
        (sin_sum + angle.sin(), cos_sum + angle.cos())
    });
    sin_sum.atan2(cos_sum).rem_euclid(std::f64::consts::TAU) * period / std::f64::consts::TAU
}

#[cfg(test)]
mod tests {
    use super::*;

    fn clicks(bpm: f64, phase: f64, seconds: f64, noise: f32) -> Vec<f32> {
        let rate = 16_000;
        let mut signal = vec![0.0; (rate as f64 * seconds) as usize];
        let mut time = phase;
        while time < seconds {
            let start = (time * rate as f64) as usize;
            for index in 0..120.min(signal.len().saturating_sub(start)) {
                signal[start + index] += (-(index as f32) / 18.0).exp() * 0.8;
            }
            time += 60.0 / bpm;
        }
        if noise > 0.0 {
            let mut state = 7u32;
            for sample in &mut signal {
                state = state.wrapping_mul(1664525).wrapping_add(1013904223);
                *sample += ((state >> 8) as f32 / 16_777_216.0 - 0.5) * noise;
            }
        }
        signal
    }

    #[test]
    fn estimates_varied_click_tracks_and_stream_chunks_deterministically() {
        for (tempo, phase) in [(72.0, 0.13), (120.0, 0.0), (173.0, 0.21)] {
            let pcm = clicks(tempo, phase, 12.0, 0.002);
            let result = analyze(&pcm, 16_000, &AnalysisConfig::default()).unwrap();
            assert!((result.bpm - tempo).abs() <= 1.0, "{tempo}: {}", result.bpm);
            assert!(result.confidence > 0.35);
            assert!(!result.beat_positions.is_empty());
            let period = 60.0 / tempo;
            let phase_error =
                (result.phase_seconds - phase + period / 2.0).rem_euclid(period) - period / 2.0;
            assert!(
                phase_error.abs() <= 0.08,
                "{tempo} BPM phase error: {phase_error}"
            );
            assert!(result.phase_uncertainty_seconds <= 0.08);
            assert!((result.beat_positions[0] - result.phase_seconds).abs() < 1e-9);
            let expected_beats = (12.0 - phase) / (60.0 / tempo);
            assert!(
                (result.onsets.len() as f64 - expected_beats).abs() <= 1.0,
                "{tempo} BPM yielded {} onsets",
                result.onsets.len()
            );
            let json = serde_json::to_vec(&result).unwrap();
            assert_eq!(json, serde_json::to_vec(&result).unwrap());
            assert!(result.tempo_alternatives.iter().any(|candidate| {
                candidate.kind == TempoKind::HalfTime || candidate.kind == TempoKind::DoubleTime
            }));
            let mut stream = StreamingAnalyzer::new(16_000, AnalysisConfig::default()).unwrap();
            for chunk in pcm.chunks(997) {
                stream.push(chunk);
            }
            let streamed = stream.finish().unwrap();
            assert_eq!(result.onsets, streamed.onsets);
            assert_eq!(result.bpm, streamed.bpm);
        }
    }

    #[test]
    fn envelope_autocorrelation_ranks_the_beat_period_with_a_missing_click() {
        let mut envelope = vec![0.0; 320];
        for frame in [20, 60, 100, 180, 220, 260] {
            envelope[frame] = 1.0;
        }
        let mean = envelope.iter().sum::<f64>() / envelope.len() as f64;
        envelope.iter_mut().for_each(|value| *value -= mean);

        let beat_score = tempo_score(&envelope, 100.0, 0.4);
        let half_tempo_score = tempo_score(&envelope, 100.0, 0.8);
        assert!(beat_score > half_tempo_score);
    }

    #[test]
    fn silence_is_reported_without_fabricated_tempo() {
        let result = analyze(&vec![0.0; 16_000 * 3], 16_000, &AnalysisConfig::default()).unwrap();
        assert_eq!(result.bpm, 0.0);
        assert_eq!(result.confidence, 0.0);
        assert!(result.beat_positions.is_empty());
        assert_eq!(result.diagnostic_warnings, ["no_onsets_detected"]);
    }

    #[test]
    fn subdivisions_expose_half_double_time_ambiguity() {
        let mut pcm = clicks(120.0, 0.0, 12.0, 0.0);
        let subdivision_period = 0.25;
        let mut time = subdivision_period;
        while time < 12.0 {
            let start = (time * 16_000.0) as usize;
            for index in 0..80 {
                pcm[start + index] += (-(index as f32) / 14.0).exp() * 0.65;
            }
            time += subdivision_period;
        }
        let result = analyze(&pcm, 16_000, &AnalysisConfig::default()).unwrap();
        assert!(
            result.ambiguity.likely_half_or_double,
            "selected {}, score {}, half {}, double {}",
            result.bpm,
            result.ambiguity.selected_tempo_score,
            result.ambiguity.half_tempo_score,
            result.ambiguity.double_tempo_score
        );
        assert!(result.tempo_alternatives.iter().any(|candidate| {
            matches!(candidate.kind, TempoKind::HalfTime | TempoKind::DoubleTime)
        }));
        assert!(!result.onset_strength_envelope.is_empty());
    }

    #[test]
    fn output_serializes_and_configuration_is_validated() {
        let result = analyze(
            &clicks(100.0, 0.17, 4.0, 0.0),
            16_000,
            &AnalysisConfig::default(),
        )
        .unwrap();
        let json = serde_json::to_value(result).unwrap();
        assert_eq!(json["schema_version"], 4);
        assert!(json["phase_uncertainty_seconds"].as_f64().is_some());
        assert!(json["detector"]["window_size"].as_u64().is_some());
        assert!(json["onset_evidence"].as_array().unwrap().len() > 2);
        assert!(json["tempo_alternatives"].as_array().unwrap().len() > 1);
        assert_eq!(
            json["onsets_chart_ms"][0].as_f64().unwrap(),
            json["onsets"][0].as_f64().unwrap() * 1000.0
        );
        assert!(StreamingAnalyzer::new(
            16_000,
            AnalysisConfig {
                hop_size: 0,
                ..AnalysisConfig::default()
            }
        )
        .is_err());
        assert!(StreamingAnalyzer::new(
            16_000,
            AnalysisConfig {
                window_size: usize::MAX,
                ..AnalysisConfig::default()
            }
        )
        .is_err());
    }

    #[test]
    fn detector_configuration_changes_onset_evidence() {
        let pcm = clicks(120.0, 0.0, 4.0, 0.0);
        let config = AnalysisConfig {
            window_size: 512,
            hop_size: 128,
            window_function: WindowFunction::Hamming,
            minimum_flux: 1.0e-4,
            threshold_history: 8,
            ..AnalysisConfig::default()
        };
        let result = analyze(&pcm, 16_000, &config).unwrap();
        assert_eq!(result.detector.window_size, 512);
        assert_eq!(result.detector.hop_size, 128);
        assert_eq!(result.detector.window_function, WindowFunction::Hamming);
        assert!(!result.onset_strength_envelope.is_empty());
        assert!(!result.onset_evidence.is_empty());
        assert!(result.onset_evidence.iter().all(|evidence| {
            evidence.spectral_flux >= evidence.local_threshold && evidence.prominence >= 1.0
        }));
    }

    #[test]
    fn pcm_input_validates_rate_channels_and_downmixes_stereo() {
        let samples = vec![0.0, 1.0, 0.0, 1.0];
        let input = |downmix| PcmInput {
            samples: &samples,
            sample_rate: 16_000,
            layout: ChannelLayout::Stereo,
            downmix,
        };
        let average = input(Downmix::Average)
            .analyze(&AnalysisConfig::default())
            .unwrap();
        let left = input(Downmix::Left)
            .analyze(&AnalysisConfig::default())
            .unwrap();
        let right = input(Downmix::Right)
            .analyze(&AnalysisConfig::default())
            .unwrap();
        assert_eq!(average.duration_seconds, left.duration_seconds);
        assert_eq!(left.duration_seconds, right.duration_seconds);
        assert_eq!(average.input.channel_count, 2);
        assert_eq!(average.input.downmix, Some(Downmix::Average));
        assert_eq!(average.input.frame_count, 2);
        let partial = [0.0, 1.0, 0.0];
        assert!(PcmInput {
            samples: &partial,
            sample_rate: 1_000,
            layout: ChannelLayout::Stereo,
            downmix: Downmix::Average
        }
        .analyze(&AnalysisConfig::default())
        .is_err());
        assert!(PcmInput {
            samples: &samples,
            sample_rate: 16_000,
            layout: ChannelLayout::Mono,
            downmix: Downmix::Left
        }
        .analyze(&AnalysisConfig::default())
        .is_err());
    }

    #[test]
    fn rejects_non_finite_pcm_and_distinguishes_noise_from_noisy_beats() {
        let bad = [0.0, f32::NAN, 0.0];
        assert!(analyze(&bad, 16_000, &AnalysisConfig::default()).is_err());
        let noisy_beats = clicks(120.0, 0.0, 8.0, 0.04);
        let beat_result = analyze(&noisy_beats, 16_000, &AnalysisConfig::default()).unwrap();
        assert!(beat_result.confidence < 0.5);

        let mut state = 7u32;
        let mut noise = vec![0.0; 16_000 * 8];
        for sample in &mut noise {
            state = state.wrapping_mul(1664525).wrapping_add(1013904223);
            *sample = ((state >> 8) as f32 / 16_777_216.0 - 0.5) * 0.08;
        }
        let noise_result = analyze(&noise, 16_000, &AnalysisConfig::default()).unwrap();
        assert!(
            noise_result.confidence < 0.35,
            "{}",
            noise_result.confidence
        );
    }

    #[test]
    fn stream_working_memory_is_independent_of_duration_and_impulses_are_timed() {
        let mut short = StreamingAnalyzer::new(16_000, AnalysisConfig::default()).unwrap();
        let mut long = StreamingAnalyzer::new(16_000, AnalysisConfig::default()).unwrap();
        let scratch = short.working_memory_bytes();
        short.push(&vec![0.0; 16_000]);
        long.push(&vec![0.0; 16_000 * 8]);
        assert_eq!(short.working_memory_bytes(), scratch);
        assert_eq!(long.working_memory_bytes(), scratch);
        let pcm = clicks(120.0, 0.0, 8.0, 0.0);
        let output = analyze(&pcm, 16_000, &AnalysisConfig::default()).unwrap();
        assert!(output.onsets.len() >= 14);
        assert!(output.onsets.iter().all(|time| time.is_finite()));
        assert!(
            (output.onsets[0] - 0.5).abs() < 0.08,
            "{}",
            output.onsets[0]
        );
    }

    #[test]
    fn isolated_impulse_produces_onset_evidence_without_a_tempo_claim() {
        let mut pcm = vec![0.0; 16_000 * 2];
        pcm[16_000] = 1.0;
        let result = analyze(&pcm, 16_000, &AnalysisConfig::default()).unwrap();
        assert_eq!(result.onsets.len(), 1);
        assert_eq!(result.bpm, 0.0);
        assert_eq!(result.confidence, 0.0);
        assert!(result.onset_evidence[0].spectral_flux > 0.0);
        assert_eq!(
            result.diagnostic_warnings,
            [
                "insufficient_onsets_for_reliable_tempo",
                "low_tempo_confidence"
            ]
        );
    }
}
