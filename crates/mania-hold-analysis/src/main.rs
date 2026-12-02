use mania_hold_analysis::{Analysis, HoldChartInput};
use std::{env, fs, io::Read};

const MAX_JSON_BYTES: usize = 16 * 1024 * 1024;

fn main() {
    if let Err(error) = run() {
        eprintln!("mania-hold-analysis: {error}");
        std::process::exit(2);
    }
}

fn run() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = env::args().collect();
    match args.get(1).map(String::as_str) {
        Some("--help") if args.len() == 2 => println!("usage: mania-hold-analysis CHART.json | -"),
        Some(path) if args.len() == 2 => {
            let bytes = if path == "-" {
                let mut input = Vec::new();
                std::io::stdin()
                    .take((MAX_JSON_BYTES + 1) as u64)
                    .read_to_end(&mut input)?;
                input
            } else {
                if fs::metadata(path)?.len() > MAX_JSON_BYTES as u64 {
                    return Err("JSON input exceeds byte limit".into());
                }
                fs::read(path)?
            };
            if bytes.len() > MAX_JSON_BYTES {
                return Err("JSON input exceeds byte limit".into());
            }
            let value: serde_json::Value = serde_json::from_slice(&bytes)?;
            let report = if value.get("chart").is_some() {
                let input: HoldChartInput = serde_json::from_value(value)?;
                Analysis::build_with_config(&input.chart, input.config, &input.interval_kinds)?
            } else {
                let chart = serde_json::from_value(value)?;
                Analysis::build(&chart)?
            };
            println!("{}", serde_json::to_string_pretty(&report)?);
        }
        _ => return Err("usage: mania-hold-analysis CHART.json | -".into()),
    }
    Ok(())
}
