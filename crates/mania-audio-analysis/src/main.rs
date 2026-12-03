use mania_audio_analysis::{
    analyze, AnalysisConfig, Downmix, InputSource, StreamingAnalyzer, WindowFunction,
    MAX_INPUT_FRAMES,
};
use serde::Deserialize;
use std::{
    env,
    error::Error,
    fs,
    io::{BufReader, Read},
    time::Instant,
};

const MAX_JSON_FIXTURE_BYTES: u64 = 64 * 1024 * 1024;

fn main() {
    if let Err(error) = run() {
        eprintln!("mania-audio-analysis: {error}");
        std::process::exit(2);
    }
}

fn run() -> Result<(), Box<dyn Error>> {
    let args: Vec<String> = env::args().collect();
    match args.get(1).map(String::as_str) {
        Some("synthetic") => {
            let kind = option(&args[2..], "--kind").unwrap_or("click");
            let bpm = parse_option(&args[2..], "--bpm", 120.0f64)?;
            let rate = parse_option(&args[2..], "--sample-rate", 16_000u32)?;
            let seconds = parse_option(&args[2..], "--seconds", 12u32)?;
            let seed = parse_option(&args[2..], "--seed", 7u32)?;
            let config = config_from_args(&args[2..])?;
            let signal = synthetic(kind, bpm, rate, seconds, seed)?;
            print_result_with_config(&signal, rate, &config, InputSource::Synthetic)
        }
        Some("benchmark") => {
            let bpm = parse_option(&args[2..], "--bpm", 123.0f64)?;
            let rate = parse_option(&args[2..], "--sample-rate", 16_000u32)?;
            let seconds = parse_option(&args[2..], "--seconds", 8u32)?;
            let signal = synthetic("click", bpm, rate, seconds, 7)?;
            let started = Instant::now();
            let config = config_from_args(&args[2..])?;
            let mut result = analyze(&signal, rate, &config)?;
            result.input.source = InputSource::Synthetic;
            let elapsed = started.elapsed();
            let sample_count = signal.len();
            let throughput = sample_count as f64 / elapsed.as_secs_f64().max(f64::MIN_POSITIVE);
            println!("{}", serde_json::to_string(&serde_json::json!({
                "schema_version": 1,
                "fixture": { "kind": "click", "sample_rate": rate, "samples": sample_count, "seconds": seconds, "target_bpm": bpm },
                "analysis": result,
                "benchmark": { "elapsed_seconds": elapsed.as_secs_f64(), "samples_per_second": throughput, "working_memory_bytes": StreamingAnalyzer::new(rate, config)?.working_memory_bytes() }
            }))?);
            Ok(())
        }
        Some("pcm-json") => {
            let path = args.get(2).ok_or("pcm-json requires a fixture path")?;
            if fs::metadata(path)?.len() > MAX_JSON_FIXTURE_BYTES {
                return Err("PCM JSON fixture exceeds 64 MiB limit".into());
            }
            let fixture: PcmFixture = serde_json::from_slice(&fs::read(path)?)?;
            print_result_with_config(
                &fixture.samples,
                fixture.sample_rate,
                &config_from_args(&args[3..])?,
                InputSource::PcmJson,
            )
        }
        Some("raw-f32le") => {
            let path = args.get(2).ok_or("raw-f32le requires a file")?;
            let rate = parse_option(&args[3..], "--sample-rate", 16_000u32)?;
            let channels = parse_option(&args[3..], "--channels", 1u8)?;
            let downmix = match option(&args[3..], "--downmix").unwrap_or("average") {
                "average" => Downmix::Average,
                "left" => Downmix::Left,
                "right" => Downmix::Right,
                _ => return Err("downmix must be average, left, or right".into()),
            };
            if !(1..=2).contains(&channels) {
                return Err("channels must be 1 or 2".into());
            }
            if channels == 1 && downmix != Downmix::Average {
                return Err("left/right downmix requires stereo input".into());
            }
            let sample_limit = MAX_INPUT_FRAMES
                .checked_mul(channels as usize)
                .and_then(|frames| frames.checked_mul(4))
                .ok_or("raw PCM limit overflow")? as u64;
            if fs::metadata(path)?.len() > sample_limit {
                return Err("raw PCM exceeds frame limit".into());
            }
            if fs::metadata(path)?.len() % (4 * channels as u64) != 0 {
                return Err("raw PCM must contain complete channel frames".into());
            }
            let file = fs::File::open(path)?;
            let mut reader = BufReader::new(file);
            let config = config_from_args(&args[3..])?;
            let mut analyzer = mania_audio_analysis::StreamingAnalyzer::new(rate, config)?;
            let mut interleaved = Vec::with_capacity(8192);
            let mut bytes = [0u8; 4];
            loop {
                let read = reader.read(&mut bytes)?;
                if read == 0 { break; }
                if read != 4 { return Err("raw PCM must end on an f32 sample boundary".into()); }
                interleaved.push(f32::from_le_bytes(bytes));
                if interleaved.len() == 8192 {
                    let mono = downmix_frames(&interleaved, channels, downmix)?;
                    analyzer.push(&mono);
                    interleaved.clear();
                }
            }
            if !interleaved.is_empty() {
                let mono = downmix_frames(&interleaved, channels, downmix)?;
                analyzer.push(&mono);
            }
            let mut result = analyzer.try_finish()?;
            result.input.source = InputSource::RawF32Le;
            result.input.channel_count = channels;
            result.input.downmix = (channels == 2).then_some(downmix);
            println!("{}", serde_json::to_string(&result)?);
            Ok(())
        }
        Some("wav") => {
            let path = args.get(2).ok_or("wav requires a file")?;
            let downmix = match option(&args[3..], "--downmix").unwrap_or("average") {
                "average" => Downmix::Average,
                "left" => Downmix::Left,
                "right" => Downmix::Right,
                _ => return Err("downmix must be average, left, or right".into()),
            };
            let config = config_from_args(&args[3..])?;
            let mut reader = hound::WavReader::open(path)?;
            let spec = reader.spec();
            if !(1..=2).contains(&spec.channels) { return Err("WAV must be mono or stereo".into()); }
            if spec.channels == 1 && downmix != Downmix::Average {
                return Err("left/right downmix requires stereo input".into());
            }
            if reader.duration() as usize > MAX_INPUT_FRAMES { return Err("WAV exceeds frame limit".into()); }
            if !(8_000..=192_000).contains(&spec.sample_rate) {
                return Err("WAV sample rate must be in 8000..=192000".into());
            }
            if reader.duration() as u64 > spec.sample_rate as u64 * 600 {
                return Err("WAV exceeds duration limit".into());
            }
            let mut analyzer = StreamingAnalyzer::new(spec.sample_rate, config)?;
            match spec.sample_format {
                hound::SampleFormat::Float => analyze_wav_samples(reader.samples::<f32>(), spec.channels, downmix, &mut analyzer, |sample| sample)?,
                hound::SampleFormat::Int => {
                    let scale = 2_f32.powi(spec.bits_per_sample as i32 - 1);
                    analyze_wav_samples(reader.samples::<i32>(), spec.channels, downmix, &mut analyzer, |sample| sample as f32 / scale)?;
                }
            }
            let mut result = analyzer.try_finish()?;
            result.input.source = InputSource::Wav;
            result.input.channel_count = spec.channels as u8;
            result.input.downmix = (spec.channels == 2).then_some(downmix);
            println!("{}", serde_json::to_string(&result)?);
            Ok(())
        }
        _ => Err("usage: mania-audio-analysis synthetic [--kind impulse-train|click|change|silence|noise|ambiguous] [--bpm N] [--sample-rate HZ] [--seconds N] [--seed N] [--window-function hann|hamming|rectangular] | pcm-json FILE | wav FILE.wav [--downmix average|left|right] | raw-f32le FILE --sample-rate HZ [--channels 1|2]".into()),
    }
}

fn analyze_wav_samples<T, I, F>(
    samples: I,
    channels: u16,
    downmix: Downmix,
    analyzer: &mut StreamingAnalyzer,
    mut convert: F,
) -> Result<(), Box<dyn Error>>
where
    I: IntoIterator<Item = Result<T, hound::Error>>,
    F: FnMut(T) -> f32,
{
    let mut frame = [0.0f32; 2];
    let mut channel = 0usize;
    let mut mono = Vec::with_capacity(4096);
    for sample in samples {
        frame[channel] = convert(sample?);
        channel += 1;
        if channel == channels as usize {
            mono.push(match downmix {
                Downmix::Average => frame[..channel].iter().sum::<f32>() / channel as f32,
                Downmix::Left => frame[0],
                Downmix::Right => frame[1],
            });
            channel = 0;
            if mono.len() == 4096 {
                analyzer.push(&mono);
                mono.clear();
            }
        }
    }
    if channel != 0 {
        return Err("WAV contains an incomplete channel frame".into());
    }
    analyzer.push(&mono);
    Ok(())
}

fn print_result_with_config(
    samples: &[f32],
    sample_rate: u32,
    config: &AnalysisConfig,
    source: InputSource,
) -> Result<(), Box<dyn Error>> {
    if samples.is_empty() || samples.len() > MAX_INPUT_FRAMES {
        return Err("PCM must contain between 1 and MAX_INPUT_FRAMES samples".into());
    }
    let mut result = analyze(samples, sample_rate, config)?;
    result.input.source = source;
    println!("{}", serde_json::to_string(&result)?);
    Ok(())
}

fn config_from_args(args: &[String]) -> Result<AnalysisConfig, Box<dyn Error>> {
    let defaults = AnalysisConfig::default();
    let window_function = match option(args, "--window-function").unwrap_or("hann") {
        "hann" => WindowFunction::Hann,
        "hamming" => WindowFunction::Hamming,
        "rectangular" => WindowFunction::Rectangular,
        _ => return Err("window function must be hann, hamming, or rectangular".into()),
    };
    let config = AnalysisConfig {
        window_size: parse_option(args, "--window-size", defaults.window_size)?,
        short_window_size: parse_option(args, "--short-window-size", defaults.short_window_size)?,
        hop_size: parse_option(args, "--hop-size", defaults.hop_size)?,
        min_bpm: parse_option(args, "--min-bpm", defaults.min_bpm)?,
        max_bpm: parse_option(args, "--max-bpm", defaults.max_bpm)?,
        peak_sensitivity: parse_option(args, "--peak-sensitivity", defaults.peak_sensitivity)?,
        threshold_history: parse_option(args, "--threshold-history", defaults.threshold_history)?,
        minimum_flux: parse_option(args, "--minimum-flux", defaults.minimum_flux)?,
        minimum_separation_seconds: parse_option(
            args,
            "--minimum-separation-seconds",
            defaults.minimum_separation_seconds,
        )?,
        multi_resolution: !args.iter().any(|arg| arg == "--single-resolution"),
        window_function,
    };
    // Reuse analyzer validation before any potentially expensive input processing.
    StreamingAnalyzer::new(16_000, config.clone())?;
    Ok(config)
}

fn downmix_frames(
    samples: &[f32],
    channels: u8,
    downmix: Downmix,
) -> Result<Vec<f32>, Box<dyn Error>> {
    if !samples.len().is_multiple_of(channels as usize) {
        return Err("raw PCM has an incomplete channel frame".into());
    }
    if channels == 1 {
        if downmix != Downmix::Average {
            return Err("left/right downmix requires stereo input".into());
        }
        return Ok(samples.to_vec());
    }
    Ok(samples
        .as_chunks::<2>()
        .0
        .iter()
        .map(|frame| match downmix {
            Downmix::Average => (frame[0] + frame[1]) * 0.5,
            Downmix::Left => frame[0],
            Downmix::Right => frame[1],
        })
        .collect())
}

#[derive(Deserialize)]
struct PcmFixture {
    sample_rate: u32,
    samples: Vec<f32>,
}

fn option<'a>(args: &'a [String], name: &str) -> Option<&'a str> {
    args.iter()
        .position(|arg| arg == name)
        .and_then(|index| args.get(index + 1))
        .map(String::as_str)
}

fn parse_option<T: std::str::FromStr>(
    args: &[String],
    name: &str,
    default: T,
) -> Result<T, Box<dyn Error>>
where
    T::Err: Error + 'static,
{
    option(args, name)
        .map(str::parse)
        .transpose()?
        .map_or(Ok(default), Ok)
}

fn synthetic(
    kind: &str,
    bpm: f64,
    rate: u32,
    seconds: u32,
    mut seed: u32,
) -> Result<Vec<f32>, Box<dyn Error>> {
    if !(30.0..=300.0).contains(&bpm) || !(8_000..=192_000).contains(&rate) || seconds == 0 {
        return Err(
            "BPM must be in 30..=300, sample rate in 8000..=192000, duration positive".into(),
        );
    }
    let count = (rate as usize)
        .checked_mul(seconds as usize)
        .ok_or("fixture size overflow")?;
    if count > MAX_INPUT_FRAMES {
        return Err("fixture exceeds PCM frame limit".into());
    }
    if !matches!(
        kind,
        "impulse"
            | "impulse-train"
            | "click"
            | "change"
            | "tempo-sweep"
            | "silence"
            | "noise"
            | "ambiguous"
    ) {
        return Err(
            "kind must be impulse-train, click, change, silence, noise, or ambiguous".into(),
        );
    }
    let mut samples = vec![0.0; count];
    if kind == "impulse" {
        let position = (rate as usize).min(count);
        if position < count {
            samples[position] = 1.0;
        }
    }
    if matches!(
        kind,
        "impulse-train" | "click" | "change" | "tempo-sweep" | "ambiguous"
    ) {
        let mut beat = 0.0f64;
        while beat < count as f64 {
            let time = beat / rate as f64;
            let tempo = if matches!(kind, "change" | "tempo-sweep") && time >= seconds as f64 / 2.0
            {
                bpm * 1.25
            } else {
                bpm
            };
            let start = beat.round() as usize;
            for (index, sample) in samples
                .iter_mut()
                .enumerate()
                .skip(start)
                .take(120.min(count - start))
            {
                *sample += (-((index - start) as f32) / 18.0).exp() * 0.8;
            }
            beat += 60.0 / tempo * rate as f64;
            if kind == "ambiguous" {
                let subdivision = start.saturating_add((30.0 / bpm * rate as f64).round() as usize);
                if subdivision < count {
                    for (index, sample) in samples
                        .iter_mut()
                        .enumerate()
                        .skip(subdivision)
                        .take(60.min(count - subdivision))
                    {
                        *sample += (-((index - subdivision) as f32) / 12.0).exp() * 0.32;
                    }
                }
            }
        }
    }
    if kind == "noise" || matches!(kind, "change" | "tempo-sweep" | "ambiguous") {
        let level = if kind == "noise" { 0.04 } else { 0.002 };
        for sample in &mut samples {
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            *sample += ((seed >> 8) as f32 / 16_777_216.0 - 0.5) * level;
        }
    }
    Ok(samples)
}
