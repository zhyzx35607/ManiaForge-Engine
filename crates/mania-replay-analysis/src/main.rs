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
            if !["perfect", "early", "late", "miss", "simultaneous", "offset", "miss-heavy"].contains(&mode) {
                return Err("fixture mode must be perfect, early, late, miss, simultaneous, offset, or miss-heavy".into());
            }
            Ok(serde_json::to_string_pretty(&fixture(mode, seed, count))?)
        }
        Some("analyze-fixture") if args.len() == 4 => {
            let mode = args[2].as_str();
            let count = args[3].parse::<usize>()?;
            if count > 100_000 { return Err("fixture object count must be at most 100000".into()); }
            let generated = fixture(mode, 1, count);
            let chart = parse_chart_json(&serde_json::to_vec(&generated["chart"])?)?;
            let replay = parse_replay_json(&serde_json::to_vec(&generated["replay"])?)?;
            let report = analyze_with_config(&chart.into(), &replay, AnalysisConfig::default())?;
            Ok(serde_json::to_string_pretty(&report)?)
        }
        _ => Err("usage: mania-replay-analysis inspect REPLAY.json | analyze CHART.json REPLAY.json|REPLAY.mfr | fixture perfect|early|late|miss|simultaneous SEED OBJECTS | analyze-fixture MODE OBJECTS".into()),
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
        let time_ms = index as i64 * if mode == "simultaneous" { 0 } else { 180 } + 500;
        let column = if mode == "simultaneous" {
            (index % 4) as u8
        } else {
            ((state >> 32) % 4) as u8
        };
        let offset = match mode {
            "perfect" | "miss" | "simultaneous" => 0,
            "early" => -8,
            "late" => 8,
            "offset" => 8,
            _ => 0,
        };
        objects.push(JsonObject {
            time_ms,
            column,
            end_time_ms: None,
        });
        if !["miss", "miss-heavy"].contains(&mode) || mode == "miss-heavy" && index % 4 == 0 {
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
    let mut paired: Vec<_> = events
        .chunks_exact(2)
        .map(|pair| [pair[0], pair[1]])
        .collect();
    paired.sort_by_key(|events| (events[0].time_ms, events[0].column));
    events = paired.into_iter().flatten().collect();
    serde_json::json!({"chart":{"keys":4,"objects":objects},"replay":Replay{keys:4,events}})
}
