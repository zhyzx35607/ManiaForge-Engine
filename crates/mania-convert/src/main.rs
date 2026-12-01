use mania_convert::{convert, import, normalize, round_trip_diff, Format, LossPolicy, Severity};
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
        return Err("usage: mania-convert parse|normalize|round-trip-diff INPUT [--from osu|json] [--output FILE] [--report FILE] | convert INPUT --to osu|json [--from osu|json] [--strict]".into());
    }
    let command = args[1].as_str();
    let input = fs::read_to_string(&args[2])?;
    let from = option(&args[3..], "--from")
        .map(str::parse)
        .transpose()?
        .unwrap_or(Format::detect(&input)?);
    match command {
        "detect" => println!("{}", Format::detect(&input)?),
        "parse" => emit(
            serde_json::to_string_pretty(&import(&input, from)?)?,
            &args[3..],
        )?,
        "normalize" => {
            let report = normalize(&input, from)?;
            emit(serde_json::to_string_pretty(&report)?, &args[3..])?;
        }
        "round-trip-diff" => emit(
            serde_json::to_string_pretty(&round_trip_diff(&input, from)?)?,
            &args[3..],
        )?,
        "convert" => {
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
            emit(output, &args[3..])?;
            if option(&args[3..], "--report").is_some() {
                write_report(serde_json::to_string_pretty(&report)?, &args[3..])?;
            } else {
                eprintln!("{}", serde_json::to_string_pretty(&report)?);
            }
        }
        _ => return Err("expected parse, convert, normalize, round-trip-diff, or detect".into()),
    }
    Ok(())
}

fn emit(value: String, args: &[String]) -> Result<(), Box<dyn std::error::Error>> {
    if let Some(path) = option(args, "--output") {
        fs::write(path, value)?;
    } else {
        println!("{value}");
    }
    Ok(())
}
fn write_report(value: String, args: &[String]) -> Result<(), Box<dyn std::error::Error>> {
    if let Some(path) = option(args, "--report") {
        fs::write(path, value)?;
    }
    Ok(())
}
fn option<'a>(args: &'a [String], name: &str) -> Option<&'a str> {
    args.windows(2)
        .find(|p| p[0] == name)
        .map(|p| p[1].as_str())
}
