use mania_parser::{parse_report, ParseReport};
use std::{env, fs, process};

fn main() {
    if let Err(error) = run() {
        eprintln!("mania-parser: {error}");
        process::exit(2);
    }
}

fn run() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = env::args().collect();
    if args.len() != 3 || args[1] != "parse" {
        return Err("usage: mania-parser parse FILE".into());
    }
    let input = fs::read_to_string(&args[2])?;
    let report: ParseReport = parse_report(&input);
    println!("{}", serde_json::to_string_pretty(&report)?);
    if report.chart.is_none() || !report.diagnostics.is_empty() {
        process::exit(1);
    }
    Ok(())
}
