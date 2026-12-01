use mania_audio::{AnalysisConfig, StreamingAnalyzer};
use std::{error::Error, path::Path};

pub fn run(path: &str) -> Result<(), Box<dyn Error>> {
    let (result, samples, sample_rate) = analyze_wav(path)?;
    if samples == 0 {
        return Err("WAV file contains no audio samples".into());
    }
    eprintln!(
        "analyzed {} samples ({:.2}s) at {} Hz, detected {} onsets and {} beats",
        samples,
        samples as f64 / sample_rate as f64,
        sample_rate,
        result.onsets.len(),
        result.beat_positions.len()
    );
    println!("{}", serde_json::to_string_pretty(&result)?);
    Ok(())
}

fn analyze_wav(path: &str) -> Result<(mania_audio::Analysis, usize, u32), Box<dyn Error>> {
    let mut reader = hound::WavReader::open(Path::new(path))?;
    let spec = reader.spec();
    if spec.channels == 0 || spec.sample_rate == 0 {
        return Err("WAV file must have a nonzero channel count and sample rate".into());
    }
    let channels = usize::from(spec.channels);
    let mut analyzer = StreamingAnalyzer::new(spec.sample_rate, AnalysisConfig::default())?;
    let samples = match spec.sample_format {
        hound::SampleFormat::Float => {
            feed_samples(reader.samples::<f32>(), channels, &mut analyzer, |value| {
                value
            })?
        }
        hound::SampleFormat::Int => {
            let scale = (1_u64 << (spec.bits_per_sample.saturating_sub(1) as u32)) as f32;
            feed_samples(reader.samples::<i32>(), channels, &mut analyzer, |value| {
                (value as f32 / scale).clamp(-1.0, 1.0)
            })?
        }
    };
    Ok((analyzer.finish(), samples, spec.sample_rate))
}

fn feed_samples<T>(
    samples: impl Iterator<Item = Result<T, hound::Error>>,
    channels: usize,
    analyzer: &mut StreamingAnalyzer,
    mut normalize: impl FnMut(T) -> f32,
) -> Result<usize, Box<dyn Error>> {
    let mut mono_chunk = Vec::with_capacity(4096);
    let mut channel_sum = 0.0;
    let mut channel_count = 0;
    let mut frame_count = 0;
    for sample in samples {
        channel_sum += normalize(sample?);
        channel_count += 1;
        if channel_count == channels {
            mono_chunk.push(channel_sum / channels as f32);
            frame_count += 1;
            channel_sum = 0.0;
            channel_count = 0;
            if mono_chunk.len() == 4096 {
                analyzer.push(&mono_chunk);
                mono_chunk.clear();
            }
        }
    }
    if channel_count != 0 {
        return Err("WAV data ends in a partial audio frame".into());
    }
    analyzer.push(&mono_chunk);
    Ok(frame_count)
}
