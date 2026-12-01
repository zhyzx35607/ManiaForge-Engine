use mania_replay::{analyze_with_config, score, AnalysisConfig, JsonChart, Replay, ScoringProfile};
use std::{env, fs, process::ExitCode};

fn main() -> ExitCode {
    match run() {
        Ok(output) => {
            println!("{output}");
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("mania-replay: {error}");
            ExitCode::FAILURE
        }
    }
}

fn run() -> Result<String, Box<dyn std::error::Error>> {
    let args: Vec<String> = env::args().collect();
    match args.get(1).map(String::as_str) {
        Some("analyze") if args.len() == 4 || args.len() == 5 => {
            let chart: JsonChart = serde_json::from_slice(&fs::read(&args[2])?)?;
            let replay: Replay = serde_json::from_slice(&fs::read(&args[3])?)?;
            let config = if args.len() == 5 { serde_json::from_slice(&fs::read(&args[4])?)? } else { AnalysisConfig::default() };
            let result = analyze_with_config(&chart.into(), &replay, config)?;
            Ok(serde_json::to_string_pretty(&result)?)
        }
        Some("score") if args.len() == 5 => {
            let chart: JsonChart = serde_json::from_slice(&fs::read(&args[2])?)?;
            let replay: Replay = serde_json::from_slice(&fs::read(&args[3])?)?;
            let profile: ScoringProfile = serde_json::from_slice(&fs::read(&args[4])?)?;
            let analysis = analyze_with_config(&chart.into(), &replay, AnalysisConfig::default())?;
            Ok(serde_json::to_string_pretty(&score(&analysis, &profile)?)?)
        }
        Some("bench") if args.len() == 3 => {
            let seed = args[2].parse::<u64>()?;
            benchmark(seed)
        }
        Some("fixture") if args.len() == 4 => {
            let seed = args[2].parse::<u64>()?;
            let objects = args[3].parse::<usize>()?;
            let (chart, replay) = fixture(seed, objects);
            Ok(serde_json::to_string_pretty(&serde_json::json!({"chart": chart, "replay": replay}))?)
        }
        _ => Err(
            "usage: mania-replay analyze CHART.json REPLAY.json [CONFIG.json] | mania-replay score CHART.json REPLAY.json PROFILE.json | mania-replay fixture SEED OBJECTS | mania-replay bench SEED".into(),
        ),
    }
}

fn fixture(seed: u64, count: usize) -> (JsonChart, Replay) {
    use mania_replay::{Action, ReplayEvent};
    let mut state = seed;
    let mut objects = Vec::with_capacity(count);
    let mut events = Vec::with_capacity(count * 2);
    for index in 0..count {
        state = state
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        let time = index as i64 * 180 + 500;
        let column = ((state >> 32) % 4) as u8;
        let offset = ((state >> 16) % 31) as i64 - 15;
        objects.push(mania_replay::JsonObject {
            time_ms: time,
            column,
            end_time_ms: None,
        });
        events.push(ReplayEvent {
            time_ms: time + offset,
            column,
            action: Action::Down,
        });
        events.push(ReplayEvent {
            time_ms: time + offset,
            column,
            action: Action::Up,
        });
    }
    (JsonChart { keys: 4, objects }, Replay { keys: 4, events })
}

fn benchmark(seed: u64) -> Result<String, Box<dyn std::error::Error>> {
    use mania_parser::{Chart, HitObject};
    use mania_replay::{analyze, Action, ReplayEvent};
    use std::time::Instant;
    let mut state = seed;
    let mut chart = Chart {
        keys: 4,
        ..Chart::default()
    };
    let mut events = Vec::new();
    for index in 0..20_000 {
        state = state
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        let time = index * 120 + (state % 9) as i64 - 4;
        let column = ((state >> 32) % 4) as u8;
        chart.hit_objects.push(HitObject {
            time,
            end_time: time,
            column,
            is_hold: false,
        });
        events.push(ReplayEvent {
            time_ms: time + ((state >> 16) % 17) as i64 - 8,
            column,
            action: Action::Down,
        });
        events.push(ReplayEvent {
            time_ms: time + ((state >> 16) % 17) as i64 - 7,
            column,
            action: Action::Up,
        });
    }
    events.sort_by_key(|event| event.time_ms);
    let replay = Replay { keys: 4, events };
    let start = Instant::now();
    let analysis = analyze(&chart, &replay, Default::default())?;
    let elapsed = start.elapsed();
    Ok(serde_json::json!({"seed": seed, "objects": analysis.total_objects, "accuracy": analysis.accuracy, "unstable_rate_ms": analysis.unstable_rate_ms, "elapsed_micros": elapsed.as_micros()}).to_string())
}
