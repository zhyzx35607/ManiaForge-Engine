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
 Some("analyze") if args.len()==4 || args.len()==5=>{let c=parse_chart_json(&fs::read(&args[2])?).map_err(|e|format!("chart: {e}"))?;let b=fs::read(&args[3])?;let r=if args[3].ends_with(".mfr"){mania_replay_analysis::parse_mfr1(std::str::from_utf8(&b)?)}else{parse_replay_json(&b)}.map_err(|e|format!("replay: {e}"))?;let config=if args.len()==5{serde_json::from_slice::<AnalysisConfig>(&fs::read(&args[4])?)?}else{AnalysisConfig::default()};Ok(serde_json::to_string_pretty(&analyze_with_config(&c.into(),&r,config)?)?)},
 Some("fixture") if args.len()==5=>{let count=args[4].parse::<usize>()?;let seed=args[3].parse::<u64>()?;if count > 20_000 { return Err("fixture object count must be at most 20000".into()); }let mode=&args[2];if !["perfect","early","late","offset","miss","simultaneous","duplicate-press","reordered-event"].contains(&mode.as_str()){return Err("fixture mode must be perfect, early, late, offset, miss, simultaneous, duplicate-press, or reordered-event".into())}Ok(serde_json::to_string_pretty(&fixture(mode,seed,count))?)},
 Some("analyze-fixture") if args.len()==4=>{let count=args[3].parse::<usize>()?;if count > 20_000 { return Err("fixture object count must be at most 20000".into()); }let generated=fixture(&args[2],1,count);let chart=parse_chart_json(&serde_json::to_vec(&generated["chart"])?)?;let replay=parse_replay_json(&serde_json::to_vec(&generated["replay"])?)?;Ok(serde_json::to_string_pretty(&analyze_with_config(&chart.into(),&replay,AnalysisConfig::default())?)?)},
 _=>Err("usage: mania-replay-analysis analyze CHART.json REPLAY.json|REPLAY.mfr [CONFIG.json] | fixture perfect|early|late|offset|miss|simultaneous|duplicate-press|reordered-event SEED OBJECTS | analyze-fixture MODE OBJECTS".into())}
}
fn fixture(mode: &str, seed: u64, count: usize) -> serde_json::Value {
    let mut state = seed;
    let mut objects = Vec::with_capacity(count);
    let mut events = Vec::with_capacity(count * 2);
    for i in 0..count {
        state = state
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        let time = 500 + i as i64 * if mode == "simultaneous" { 0 } else { 180 };
        let lane = if mode == "simultaneous" {
            (i % 4) as u8
        } else {
            ((state >> 32) % 4) as u8
        };
        objects.push(JsonObject {
            time_ms: time,
            column: lane,
            end_time_ms: None,
        });
        if mode != "miss" {
            let t = time
                + match mode {
                    "early" => -8,
                    "late" | "offset" => 8,
                    _ => 0,
                };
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
