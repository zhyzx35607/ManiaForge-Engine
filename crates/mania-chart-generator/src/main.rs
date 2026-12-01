use mania_chart_generator::{generate, DifficultyRange, GenerationConfig, HoldPolicy};
use mania_timing::TimingPoint;
use std::{
    env, fs,
    io::{self, Read},
};

fn main() {
    if let Err(error) = run() {
        eprintln!("mania-chart-generator: {error}");
        std::process::exit(2);
    }
}

fn run() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = env::args().skip(1).collect();
    if args.first().is_some_and(|arg| arg == "--synthetic") {
        let beats = args.get(1).map_or(Ok(32), |v| v.parse::<u32>())?;
        let seed = args.get(2).map_or(Ok(1), |v| v.parse::<u64>())?;
        let target = args.get(3).map(|v| v.parse::<f64>()).transpose()?;
        let config = GenerationConfig {
            lanes: 4,
            seed,
            beats,
            subdivision: 4,
            start_beat: 0.0,
            timing: vec![TimingPoint::Tempo {
                time_ms: 0.0,
                beat_length_ms: 500.0,
            }],
            target_notes_per_beat: 1.0,
            max_notes_per_beat: 2,
            max_chord_size: 2,
            hold_policy: HoldPolicy::Optional,
            minimum_spacing_ms: 60,
            max_repeated_lane: 2,
            transition_bias: 0.35,
            sections: vec![],
            target_difficulty: target.map(|value| DifficultyRange {
                min: value * 0.95,
                max: value * 1.05,
            }),
            max_iterations: 24,
        };
        println!("{}", serde_json::to_string_pretty(&generate(&config)?)?);
        return Ok(());
    }
    let input = match args.first().map(String::as_str) {
        Some("-") | None => {
            let mut value = String::new();
            io::stdin().read_to_string(&mut value)?;
            value
        }
        Some(path) => fs::read_to_string(path)?,
    };
    let config: GenerationConfig = serde_json::from_str(&input)?;
    println!("{}", serde_json::to_string_pretty(&generate(&config)?)?);
    Ok(())
}
