use mania_difficulty::{analyze_events, events_from_chart, EngineConfig};
use mania_parser::{parse, Chart};
use std::{env, fs};

fn main() {
    if let Err(error) = run() {
        eprintln!("mania-difficulty: {error}");
        std::process::exit(2);
    }
}

fn run() -> Result<(), Box<dyn std::error::Error>> {
    let args = env::args().collect::<Vec<_>>();
    if args.len() < 2 {
        return Err("usage: mania-difficulty CHART.json|CHART.osu [--section-ms N]".into());
    }
    let input = fs::read_to_string(&args[1])?;
    let chart = if input.trim_start().starts_with('{') {
        serde_json::from_str::<Chart>(&input)?
    } else {
        parse(&input)?
    };
    let section_ms = args
        .windows(2)
        .find(|pair| pair[0] == "--section-ms")
        .map(|pair| pair[1].parse::<i64>())
        .transpose()?
        .unwrap_or(400);
    let decay_ms = args
        .windows(2)
        .find(|pair| pair[0] == "--decay-ms")
        .map(|pair| pair[1].parse::<f64>())
        .transpose()?
        .unwrap_or(1000.0);
    let config = EngineConfig {
        section_ms,
        decay_ms,
        ..EngineConfig::default()
    };
    let report = analyze_events(&events_from_chart(&chart)?, &config)?;
    println!("{}", serde_json::to_string_pretty(&report)?);
    Ok(())
}
