use mania_chart_converter::{
    convert, export, import, normalize, round_trip_diff, summarize, Format, LossPolicy, Severity,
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
        return Err("usage: mania-chart-converter detect|validate|parse|normalize|summary|round-trip-diff INPUT [--from osu|json] [--output FILE] [--report FILE] | convert INPUT --to osu|json [--from osu|json] [--strict] [--output FILE] [--report FILE]".into());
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
            let (_, report) = convert(&input, from, to, policy)?;
            let mut canonical = report.chart.clone();
            canonical.normalize();
            let output = match to {
                Format::Json => export(&canonical, to)?,
                Format::Osu => export(&canonical, to)?,
            };
            emit(output, &args[3..])?;
            if option(&args[3..], "--report").is_some() {
                write_report(serde_json::to_string_pretty(&report)?, &args[3..])?;
            } else {
                eprintln!("{}", serde_json::to_string_pretty(&report)?);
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
        let (_, report) = convert(source, Format::Osu, Format::Json, LossPolicy::default())
            .expect("synthetic fixture should convert");
        let mut expected = report.chart;
        expected.normalize();
        let output = serde_json::to_string_pretty(&expected).unwrap();
        let actual: mania_chart_converter::CanonicalChart = serde_json::from_str(&output).unwrap();
        assert_eq!(actual, expected);
        assert_eq!(actual.hit_objects.len(), 2);
    }
}
