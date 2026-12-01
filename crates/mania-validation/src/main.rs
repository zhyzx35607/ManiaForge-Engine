use mania_parser::Chart;
use std::{env, fs, process};

fn main() {
    if let Err(error) = run() {
        eprintln!("mania-validation: {error}");
        process::exit(2);
    }
}

fn run() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = env::args().collect();
    if args.len() != 3 || args[1] != "validate" {
        return Err("usage: mania-validation validate CHART.json".into());
    }
    let chart: Chart = serde_json::from_slice(&fs::read(&args[2])?)?;
    let report = mania_validation::validate(&chart, &mania_validation::ValidationConfig::default());
    println!("{}", serde_json::to_string_pretty(&report)?);
    Ok(())
}
