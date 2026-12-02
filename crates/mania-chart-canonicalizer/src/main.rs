use mania_chart_canonicalizer::{normalize_json, normalize_osu, summary};
use std::{env, fs};

fn main() {
    if let Err(error) = run() {
        eprintln!("mania-chart-canonicalizer: {error}");
        std::process::exit(2);
    }
}

fn run() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = env::args().collect();
    if args.len() < 2 {
        return Err("usage: mania-chart-canonicalizer INPUT [--format osu|json] [--summary] [--output FILE]".into());
    }
    let input = fs::read_to_string(&args[1])?;
    let format = option(&args[2..], "--format").unwrap_or_else(|| {
        if input.trim_start().starts_with('{') {
            "json"
        } else {
            "osu"
        }
    });
    let report = match format {
        "osu" => normalize_osu(&input)?,
        "json" => normalize_json(&input)?,
        _ => return Err("format must be osu or json".into()),
    };
    let value = if args.iter().any(|arg| arg == "--summary") {
        serde_json::to_string_pretty(&summary(&report.chart))?
    } else {
        serde_json::to_string_pretty(&report)?
    };
    if let Some(path) = option(&args[2..], "--output") {
        fs::write(path, value)?;
    } else {
        println!("{value}");
    }
    Ok(())
}

fn option<'a>(args: &'a [String], key: &str) -> Option<&'a str> {
    args.windows(2)
        .find(|pair| pair[0] == key)
        .map(|pair| pair[1].as_str())
}
