use mania_judgement::{simulate_with_offset, Ruleset, SimulationInput};
use mania_timing::load_preferences;
use std::{env, fs, process::ExitCode};

fn main() -> ExitCode {
    match run() {
        Ok(output) => {
            println!("{output}");
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("mania-judgement: {error}");
            ExitCode::FAILURE
        }
    }
}

fn run() -> Result<String, Box<dyn std::error::Error>> {
    let args: Vec<String> = env::args().collect();
    if args.len() == 2 && args[1] == "settings" {
        return Ok(serde_json::to_string_pretty(&load_preferences()?)?);
    }
    if !(args.len() == 3 || args.len() == 5) || args[1] != "run" {
        return Err(
            "usage: mania-judgement run FIXTURE.json [--ruleset ID] | mania-judgement settings"
                .into(),
        );
    }
    let mut input: SimulationInput = serde_json::from_slice(&fs::read(&args[2])?)?;
    if args.len() == 5 && args[3] == "--ruleset" {
        input.ruleset = match args[4].as_str() {
            "standard-v1" => Ruleset::standard(),
            id => return Err(format!("unknown ruleset {id}").into()),
        };
    } else if args.len() != 3 {
        return Err("expected --ruleset ID".into());
    }
    let preferences = load_preferences()?;
    Ok(serde_json::to_string_pretty(&simulate_with_offset(
        &input,
        preferences.timing_offset_ms,
    )?)?)
}
