use mania_scoring::{simulate, SimulationInput};
use std::{env, fs, process::ExitCode};

fn main() -> ExitCode {
    match run() {
        Ok(output) => {
            println!("{output}");
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("mania-scoring: {error}");
            ExitCode::FAILURE
        }
    }
}

fn run() -> Result<String, Box<dyn std::error::Error>> {
    let args: Vec<String> = env::args().collect();
    if args.len() != 3 || args[1] != "evaluate" {
        return Err("usage: mania-scoring evaluate INPUT.json".into());
    }
    let input: SimulationInput = serde_json::from_slice(&fs::read(&args[2])?)?;
    Ok(serde_json::to_string_pretty(&simulate(&input)?)?)
}
