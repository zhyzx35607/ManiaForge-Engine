use mania_replay_analysis::{
    analyze_with_config, parse_chart_json, parse_replay_json, Action, AnalysisConfig, JsonChart,
    JsonObject, Replay, ReplayEvent,
};
use std::{env, fs, process::ExitCode};
fn main() -> ExitCode {
    match run() {
        Ok(json) => {
            println!("{json}");
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("mania-replay-analysis: {e}");
            ExitCode::FAILURE
        }
    }
}
fn run() -> Result<String, Box<dyn std::error::Error>> {
    let args: Vec<String> = env::args().collect();
    match args.get(1).map(String::as_str){
 Some("inspect") if args.len()==3=>Ok(serde_json::to_string_pretty(&parse_replay_json(&fs::read(&args[2])?)?)?),
 Some("analyze") if args.len()==4=>{let c=parse_chart_json(&fs::read(&args[2])?)?;let b=fs::read(&args[3])?;let r=if args[3].ends_with(".mfr"){mania_replay_analysis::parse_mfr1(std::str::from_utf8(&b)?)?}else{parse_replay_json(&b)?};Ok(serde_json::to_string_pretty(&analyze_with_config(&c.into(),&r,AnalysisConfig::default())?)?)},
 Some("fixture") if args.len()==5=>{let count=args[4].parse::<usize>()?;let seed=args[3].parse::<u64>()?;if count>100_000{return Err("fixture object count must be at most 100000".into())}let mode=&args[2];if !["perfect","offset","miss","duplicate-press","reordered-event"].contains(&mode.as_str()){return Err("fixture mode must be perfect, offset, miss, duplicate-press, or reordered-event".into())}Ok(serde_json::to_string_pretty(&fixture(mode,seed,count))?)},
 _=>Err("usage: mania-replay-analysis analyze CHART.json REPLAY.json|REPLAY.mfr | fixture perfect|offset|miss|duplicate-press|reordered-event SEED OBJECTS".into())}
}
fn fixture(mode: &str, seed: u64, count: usize) -> serde_json::Value {
    let mut state = seed;
    let mut objects = Vec::with_capacity(count);
    let mut events = Vec::with_capacity(count * 2);
    for i in 0..count {
        state = state
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        let time = 500 + i as i64 * 180;
        let lane = ((state >> 32) % 4) as u8;
        objects.push(JsonObject {
            time_ms: time,
            column: lane,
            end_time_ms: None,
        });
        if mode != "miss" {
            let t = time + if mode == "offset" { 8 } else { 0 };
            events.push(ReplayEvent {
                time_ms: t,
                column: lane,
                action: Action::Down,
            });
            events.push(ReplayEvent {
                time_ms: t,
                column: lane,
                action: Action::Up,
            });
        }
    }
    if mode == "duplicate-press" && count > 0 {
        let lane = objects[count - 1].column;
        let time = objects[count - 1].time_ms + 500;
        events.push(ReplayEvent {
            time_ms: time,
            column: lane,
            action: Action::Down,
        });
        events.push(ReplayEvent {
            time_ms: time,
            column: lane,
            action: Action::Up,
        });
    }
    if mode == "reordered-event" && events.len() >= 2 {
        let last = events.len() - 1;
        events.swap(0, last);
    }
    serde_json::json!({"schema_version":1,"chart":JsonChart{keys:4,objects},"replay":Replay{keys:4,events}})
}
