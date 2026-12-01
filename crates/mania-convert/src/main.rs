use mania_convert::{convert, Format, LossPolicy, Severity};
use std::{env, fs};

fn main() {
    if let Err(error) = run() {
        eprintln!("mania-convert: {error}");
        std::process::exit(2);
    }
}
fn run() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = env::args().collect();
    if args.len() < 3 {
        return Err("usage: mania-convert detect FILE | convert INPUT --to osu|json [--from osu|json] [--strict] [--report FILE] [--output FILE]".into());
    }
    if args[1] == "detect" {
        let input = fs::read_to_string(&args[2])?;
        println!("{}", Format::detect(&input)?);
        return Ok(());
    }
    if args[1] != "convert" {
        return Err("expected detect or convert".into());
    }
    let input = fs::read_to_string(&args[2])?;
    let from = option(&args[3..], "--from")
        .map(str::parse)
        .transpose()?
        .unwrap_or(Format::detect(&input)?);
    let to = option(&args[3..], "--to")
        .ok_or("--to is required")?
        .parse()?;
    let policy = if args.iter().any(|v| v == "--strict") {
        LossPolicy {
            max_severity: Severity::Info,
            allow_count: 0,
        }
    } else {
        LossPolicy::default()
    };
    let (output, report) = convert(&input, from, to, policy)?;
    if let Some(path) = option(&args[3..], "--output") {
        fs::write(path, output)?;
    } else {
        println!("{output}");
    }
    let json = serde_json::to_string_pretty(&report)?;
    if let Some(path) = option(&args[3..], "--report") {
        fs::write(path, json)?;
    } else {
        eprintln!("{json}");
    }
    Ok(())
}
fn option<'a>(args: &'a [String], name: &str) -> Option<&'a str> {
    args.windows(2)
        .find(|p| p[0] == name)
        .map(|p| p[1].as_str())
}
