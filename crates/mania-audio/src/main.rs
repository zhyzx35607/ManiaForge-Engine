use mania_audio::{analyze, AnalysisConfig};
use std::{env, error::Error, fs};

fn main() {
    if let Err(error) = run() {
        eprintln!("mania-audio: {error}");
        std::process::exit(2);
    }
}

fn run() -> Result<(), Box<dyn Error>> {
    let args: Vec<String> = env::args().collect();
    if args.len() < 2 {
        return Err("usage: mania-audio synthetic [--bpm N] [--sample-rate HZ] [--seconds N] [--seed N] | pcm-json FILE.json".into());
    }
    let (pcm, sample_rate) = match args[1].as_str() {
        "synthetic" => {
            let bpm = option(&args[2..], "--bpm")
                .unwrap_or("120")
                .parse::<f64>()?;
            let rate = option(&args[2..], "--sample-rate")
                .unwrap_or("44100")
                .parse::<u32>()?;
            let seconds = option(&args[2..], "--seconds")
                .unwrap_or("12")
                .parse::<u32>()?;
            let seed = option(&args[2..], "--seed").unwrap_or("7").parse::<u32>()?;
            if !bpm.is_finite() || bpm < 30.0 || bpm > 300.0 || rate == 0 || seconds == 0 {
                return Err(
                    "BPM must be in 30..=300 and sample rate and duration must be positive".into(),
                );
            }
            (click_track(bpm, rate, seconds, seed)?, rate)
        }
        "pcm-json" => {
            let path = args.get(2).ok_or("pcm-json requires a JSON file")?;
            let input: PcmFixture = serde_json::from_slice(&fs::read(path)?)?;
            if input.sample_rate == 0 {
                return Err("sample rate must be greater than zero".into());
            }
            (input.samples, input.sample_rate)
        }
        _ => return Err("expected synthetic or pcm-json command".into()),
    };
    if pcm.is_empty() || pcm.len() > mania_audio::MAX_INPUT_FRAMES {
        return Err("PCM must contain between 1 and MAX_INPUT_FRAMES samples".into());
    }
    let result = analyze(&pcm, sample_rate, &AnalysisConfig::default())?;
    println!("{}", serde_json::to_string(&result)?);
    Ok(())
}

#[derive(serde::Deserialize)]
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

fn click_track(
    bpm: f64,
    sample_rate: u32,
    seconds: u32,
    mut state: u32,
) -> Result<Vec<f32>, Box<dyn Error>> {
    let frames = (sample_rate as usize)
        .checked_mul(seconds as usize)
        .ok_or("fixture size overflow")?;
    if frames > mania_audio::MAX_INPUT_FRAMES {
        return Err("fixture exceeds PCM frame limit".into());
    }
    let mut samples = vec![0.0; frames];
    let interval = 60.0 / bpm * sample_rate as f64;
    let mut beat = 0.0;
    while beat < frames as f64 {
        let start = beat.round() as usize;
        for (index, sample) in samples
            .iter_mut()
            .enumerate()
            .skip(start)
            .take(120.min(frames - start))
        {
            *sample += (-((index - start) as f32 / 18.0)).exp() * 0.8;
        }
        beat += interval;
    }
    for sample in &mut samples {
        state = state.wrapping_mul(1664525).wrapping_add(1013904223);
        *sample += ((state >> 8) as f32 / 16_777_216.0 - 0.5) * 0.001;
    }
    Ok(samples)
}
