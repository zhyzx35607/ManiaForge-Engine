use mania_chart_parser::{parse_report_with_limits, ParserLimits};
use std::{env, fs::File, io::Read, process};

fn main() {
    if let Err(error) = run() {
        eprintln!("mania-chart-parser: {error}");
        process::exit(2);
    }
}

fn run() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = env::args().skip(1);
    let path = args.next().ok_or("usage: mania-chart-parser FILE.osu")?;
    if args.next().is_some() {
        return Err("usage: mania-chart-parser FILE.osu".into());
    }
    let limits = ParserLimits::default();
    let mut input = Vec::new();
    File::open(path)?
        .take((limits.max_input_bytes + 1) as u64)
        .read_to_end(&mut input)?;
    let report = match std::str::from_utf8(&input) {
        Ok(text) => parse_report_with_limits(text, &limits),
        Err(_) => {
            let mut report = parse_report_with_limits("", &limits);
            report.chart = None;
            report.diagnostics.push(mania_chart_parser::Diagnostic {
                severity: mania_chart_parser::Severity::Error,
                code: mania_chart_parser::DiagnosticCode::MalformedValue,
                message: "input is not valid UTF-8".into(),
                location: mania_chart_parser::SourceLocation { line: 1, column: 1 },
            });
            report
        }
    };
    println!("{}", serde_json::to_string(&report)?);
    if report.chart.is_none() || !report.diagnostics.is_empty() {
        process::exit(1);
    }
    Ok(())
}
