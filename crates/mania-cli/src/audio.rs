use mania_audio::{AnalysisConfig, ChannelLayout, Downmix, PcmInput};
use std::{error::Error, path::Path};

pub fn run(path: &str) -> Result<(), Box<dyn Error>> {
    let result = analyze_wav(path)?;
    println!("{}", serde_json::to_string(&result)?);
    Ok(())
}

fn analyze_wav(path: &str) -> Result<mania_audio::Analysis, Box<dyn Error>> {
    let mut reader = hound::WavReader::open(Path::new(path))?;
    let spec = reader.spec();
    if spec.channels == 0 || spec.sample_rate == 0 {
        return Err("WAV file must have a nonzero channel count and sample rate".into());
    }
    let channels = usize::from(spec.channels);
    let mut pcm = Vec::new();
    let samples = match spec.sample_format {
        hound::SampleFormat::Float => {
            feed_samples(reader.samples::<f32>(), channels, &mut pcm, |value| value)?
        }
        hound::SampleFormat::Int => {
            let scale = (1_u64 << (spec.bits_per_sample.saturating_sub(1) as u32)) as f32;
            feed_samples(reader.samples::<i32>(), channels, &mut pcm, |value| {
                (value as f32 / scale).clamp(-1.0, 1.0)
            })?
        }
    };
    if samples > mania_audio::MAX_INPUT_FRAMES {
        return Err("WAV exceeds PCM frame limit".into());
    }
    let layout = match channels {
        1 => ChannelLayout::Mono,
        2 => ChannelLayout::Stereo,
        _ => return Err("WAV supports mono or stereo audio".into()),
    };
    let result = PcmInput {
        samples: &pcm,
        sample_rate: spec.sample_rate,
        layout,
        downmix: Downmix::Average,
    }
    .analyze(&AnalysisConfig::default())?;
    if samples == 0 {
        return Err("WAV file contains no audio samples".into());
    }
    Ok(result)
}

fn feed_samples<T>(
    samples: impl Iterator<Item = Result<T, hound::Error>>,
    channels: usize,
    pcm: &mut Vec<f32>,
    mut normalize: impl FnMut(T) -> f32,
) -> Result<usize, Box<dyn Error>> {
    let mut channel_count = 0;
    let mut frame_count = 0;
    for sample in samples {
        pcm.push(normalize(sample?));
        channel_count += 1;
        if channel_count == channels {
            frame_count += 1;
            if frame_count > mania_audio::MAX_INPUT_FRAMES {
                return Err("WAV exceeds PCM frame limit".into());
            }
            channel_count = 0;
        }
    }
    if channel_count != 0 {
        return Err("WAV data ends in a partial audio frame".into());
    }
    Ok(frame_count)
}
