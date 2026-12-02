use mania_replay_analysis::{
    analyze_with_config, parse_chart_json, parse_replay_json, AnalysisConfig,
};
use std::{env, fs, process::ExitCode};

fn main() -> ExitCode {
    match run() {
        Ok(json) => {
            println!("{json}");
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("mania-replay-analysis: {error}");
            ExitCode::FAILURE
        }
    }
}

fn run() -> Result<String, Box<dyn std::error::Error>> {
    let args: Vec<String> = env::args().collect();
    match args.get(1).map(String::as_str) {
        Some("inspect") if args.len() == 3 => {
            let bytes = fs::read(&args[2])?;
            let replay = parse_replay_json(&bytes)?;
            Ok(serde_json::to_string_pretty(&replay)?)
        }
        Some("analyze") if args.len() == 4 => {
            let chart = parse_chart_json(&fs::read(&args[2])?)?;
            let replay_bytes = fs::read(&args[3])?;
            let replay = if args[3].ends_with(".mfr") {
                mania_replay_analysis::parse_mfr1(std::str::from_utf8(&replay_bytes)?)?
            } else {
                parse_replay_json(&replay_bytes)?
            };
            let result = analyze_with_config(&chart.into(), &replay, AnalysisConfig::default())?;
            Ok(serde_json::to_string_pretty(&result)?)
        }
        Some("fixture") if args.len() == 5 => {
            let seed = args[3].parse::<u64>()?;
            let count = args[4].parse::<usize>()?;
            if count > 100_000 {
                return Err("fixture object count must be at most 100000".into());
            }
            let mode = args[2].as_str();
            if !["perfect", "offset", "miss-heavy"].contains(&mode) {
                return Err("fixture mode must be perfect, offset, or miss-heavy".into());
            }
            Ok(serde_json::to_string_pretty(&fixture(mode, seed, count))?)
        }
        _ => Err("usage: mania-replay-analysis inspect REPLAY.json | analyze CHART.json REPLAY.json|REPLAY.mfr | fixture perfect|offset|miss-heavy SEED OBJECTS".into()),
    }
}

fn fixture(mode: &str, seed: u64, count: usize) -> serde_json::Value {
    use mania_replay_analysis::{Action, JsonObject, Replay, ReplayEvent};
    let mut state = seed;
    let mut objects = Vec::with_capacity(count);
    let mut events = Vec::with_capacity(count * 2);
    for index in 0..count {
        state = state
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        let time_ms = index as i64 * 180 + 500;
        let column = ((state >> 32) % 4) as u8;
        let offset = match mode {
            "perfect" => 0,
            "offset" => 8,
            _ => 0,
        };
        objects.push(JsonObject {
            time_ms,
            column,
            end_time_ms: None,
        });
        if mode != "miss-heavy" || index % 4 == 0 {
            events.push(ReplayEvent {
                time_ms: time_ms + offset,
                column,
                action: Action::Down,
            });
            events.push(ReplayEvent {
                time_ms: time_ms + offset,
                column,
                action: Action::Up,
            });
        }
    }
    serde_json::json!({"chart":{"keys":4,"objects":objects},"replay":Replay{keys:4,events}})
}
