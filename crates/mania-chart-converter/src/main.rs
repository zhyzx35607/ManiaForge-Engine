use mania_chart_converter::{
    convert_detailed, import, normalize, round_trip_diff, summarize, Format, LossPolicy, Severity,
};
use std::{
    env,
    fs::{self, File},
    io::Read,
};

fn main() {
    if let Err(error) = run() {
        eprintln!("mania-chart-converter: {error}");
        std::process::exit(2);
    }
}

fn run() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = env::args().collect();
    if args.len() < 3 {
        return Err("usage: mania-chart-converter detect|validate|parse|normalize|summary|round-trip-diff INPUT [--from osu|json|sm] [--output FILE] [--report FILE] | convert INPUT --to osu|json|sm [--from osu|json|sm] [--strict] [--output FILE] [--report FILE]".into());
    }
    let command = args[1].as_str();
    let mut bytes = Vec::new();
    File::open(&args[2])?
        .take((mania_parser::MAX_INPUT_BYTES + 1) as u64)
        .read_to_end(&mut bytes)?;
    if bytes.len() > mania_parser::MAX_INPUT_BYTES {
        return Err(format!("input exceeds {} byte limit", mania_parser::MAX_INPUT_BYTES).into());
    }
    let input = String::from_utf8(bytes)?;
    let from = option(&args[3..], "--from")
        .map(str::parse)
        .transpose()?
        .unwrap_or(Format::detect(&input)?);
    match command {
        "detect" => println!("{}", Format::detect(&input)?),
        "validate" => {
            let report = import(&input, from)?;
            emit(
                serde_json::to_string_pretty(&report.diagnostics)?,
                &args[3..],
            )?;
            if report
                .diagnostics
                .iter()
                .any(|d| d.severity == Severity::Error)
            {
                return Err("chart validation reported errors".into());
            }
        }
        "parse" => emit(
            serde_json::to_string_pretty(&import(&input, from)?)?,
            &args[3..],
        )?,
        "normalize" => {
            let report = normalize(&input, from)?;
            emit(serde_json::to_string_pretty(&report)?, &args[3..])?;
        }
        "summary" => {
            let report = import(&input, from)?;
            emit(
                serde_json::to_string_pretty(&summarize(&report.chart))?,
                &args[3..],
            )?;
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
            let outcome = convert_detailed(&input, from, to, policy)?;
            if let Some(output) = outcome.output {
                emit(output, &args[3..])?;
            }
            let report = serde_json::to_string_pretty(&outcome.report)?;
            if option(&args[3..], "--report").is_some() {
                write_report(report, &args[3..])?;
            } else {
                eprintln!("{report}");
            }
            if outcome.rejected_by_policy {
                return Err("conversion rejected; see diagnostics in the report".into());
            }
        }
        _ => {
            return Err(
                "expected parse, convert, validate, normalize, summary, round-trip-diff, or detect"
                    .into(),
            )
        }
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn synthetic_osu_convert_emits_canonical_chart_json() {
        let source = include_str!("../fixtures/synthetic.osu");
        let outcome = convert_detailed(source, Format::Osu, Format::Json, LossPolicy::default())
            .expect("synthetic fixture should convert");
        let output = outcome.output.expect("supported fixture should convert");
        let report = outcome.report;
        let mut expected = report.chart;
        expected.normalize();
        let actual = import(&output, Format::Json)
            .expect("emitted JSON should parse")
            .chart;
        assert_eq!(actual.to_chart(), expected.to_chart());
        assert_eq!(actual.hit_objects.len(), 2);
    }
}
