use mania_audio_analysis::{analyze, AnalysisConfig, MAX_INPUT_FRAMES};
use serde::Deserialize;
use std::{env, error::Error, fs};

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
            let signal = synthetic(kind, bpm, rate, seconds, seed)?;
            print_result(&signal, rate)
        }
        Some("pcm-json") => {
            let path = args.get(2).ok_or("pcm-json requires a fixture path")?;
            let fixture: PcmFixture = serde_json::from_slice(&fs::read(path)?)?;
            print_result(&fixture.samples, fixture.sample_rate)
        }
        _ => Err("usage: mania-audio-analysis synthetic [--kind click|change|silence|noise] [--bpm N] [--sample-rate HZ] [--seconds N] [--seed N] | pcm-json FILE".into()),
    }
}

fn print_result(samples: &[f32], sample_rate: u32) -> Result<(), Box<dyn Error>> {
    if samples.is_empty() || samples.len() > MAX_INPUT_FRAMES {
        return Err("PCM must contain between 1 and MAX_INPUT_FRAMES samples".into());
    }
    let result = analyze(samples, sample_rate, &AnalysisConfig::default())?;
    println!("{}", serde_json::to_string(&result)?);
    Ok(())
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
    if !matches!(kind, "click" | "change" | "silence" | "noise") {
        return Err("kind must be click, change, silence, or noise".into());
    }
    let mut samples = vec![0.0; count];
    if kind == "click" || kind == "change" {
        let mut beat = 0.0f64;
        while beat < count as f64 {
            let time = beat / rate as f64;
            let tempo = if kind == "change" && time >= seconds as f64 / 2.0 {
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
        }
    }
    if kind == "noise" || kind == "change" {
        let level = if kind == "noise" { 0.04 } else { 0.002 };
        for sample in &mut samples {
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            *sample += ((seed >> 8) as f32 / 16_777_216.0 - 0.5) * level;
        }
    }
    Ok(samples)
}
