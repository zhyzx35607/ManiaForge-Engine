use mania_audio_fingerprint::{fingerprint, match_fingerprints, FingerprintConfig};
use serde::Deserialize;
use std::{env, error::Error, fs};

#[derive(Deserialize)]
struct Fixture {
    sample_rate: u32,
    samples: Vec<f32>,
}

fn main() {
    if let Err(error) = run() {
        eprintln!("mania-audio-fingerprint: {error}");
        std::process::exit(2);
    }
}

fn run() -> Result<(), Box<dyn Error>> {
    let args: Vec<String> = env::args().collect();
    match args.get(1).map(String::as_str) {
        Some("fingerprint") if args.len() == 3 => {
            let input: Fixture = serde_json::from_slice(&fs::read(&args[2])?)?;
            let result = fingerprint(
                &input.samples,
                input.sample_rate,
                &FingerprintConfig::default(),
            )?;
            println!("{}", serde_json::to_string(&result)?);
        }
        Some("match") if args.len() == 4 => {
            let first = mania_audio_fingerprint::deserialize(&fs::read(&args[2])?)?;
            let second = mania_audio_fingerprint::deserialize(&fs::read(&args[3])?)?;
            let result = match_fingerprints(&first, &second, 16)?;
            println!("{}", serde_json::to_string(&result)?);
        }
        _ => return Err(
            "usage: mania-audio-fingerprint fingerprint PCM.json | match FIRST.json SECOND.json"
                .into(),
        ),
    }
    Ok(())
}
