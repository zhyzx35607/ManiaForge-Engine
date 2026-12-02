use mania_parser::{parse_report, ChartEvent, ParseReport, ParserLimits, StreamingParser};
use std::{env, fs, fs::File, process};

fn main() {
    if let Err(error) = run() {
        eprintln!("mania-parser: {error}");
        process::exit(2);
    }
}

fn run() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = env::args().collect();
    if (args.len() == 3 || args.len() == 4) && args[1] == "stream-validate" {
        let chunk_size = args
            .get(3)
            .map(|value| value.parse::<usize>())
            .transpose()?
            .unwrap_or(8192);
        if chunk_size == 0 {
            return Err("chunk size must be greater than zero".into());
        }
        return stream_validate(&args[2], chunk_size);
    }
    if args.len() != 3 || args[1] != "parse" {
        return Err(
            "usage: mania-parser parse FILE | mania-parser stream-validate FILE [CHUNK_BYTES]"
                .into(),
        );
    }
    let input = fs::read_to_string(&args[2])?;
    let report: ParseReport = parse_report(&input);
    println!("{}", serde_json::to_string_pretty(&report)?);
    if report.chart.is_none() || !report.diagnostics.is_empty() {
        process::exit(1);
    }
    Ok(())
}

fn stream_validate(path: &str, chunk_size: usize) -> Result<(), Box<dyn std::error::Error>> {
    let mut file = File::open(path)?;
    let mut headers = 0usize;
    let mut timing_points = 0usize;
    let mut notes = 0usize;
    let mut normalized = Vec::new();
    let mut parser = StreamingParser::new(ParserLimits::default());
    let mut buffer = vec![0u8; chunk_size];
    let mut record_event = |event| match event {
        ChartEvent::Header {
            section,
            key,
            value,
            ..
        } => {
            headers += 1;
            normalized.push(
                serde_json::json!({"kind":"header","section":section,"key":key,"value":value}),
            );
        }
        ChartEvent::Timing { point, .. } => {
            timing_points += 1;
            normalized.push(serde_json::json!({"kind":"timing","time":point.time,"beat_length":point.beat_length,"uninherited":point.uninherited}));
        }
        ChartEvent::Note { object, .. } => {
            notes += 1;
            normalized.push(serde_json::json!({"kind":"note","time":object.time,"end_time":object.end_time,"column":object.column,"is_hold":object.is_hold}));
        }
    };
    loop {
        let count = std::io::Read::read(&mut file, &mut buffer)?;
        if count == 0 {
            break;
        }
        parser.push_with(&buffer[..count], &mut record_event);
    }
    parser.finish_with(record_event);
    let diagnostics = parser.diagnostics().to_vec();
    println!(
        "{}",
        serde_json::json!({"statistics":{"headers":headers,"timing_points":timing_points,"notes":notes},"diagnostics":diagnostics,"normalized_events":normalized})
    );
    if !diagnostics.is_empty() {
        process::exit(1);
    }
    Ok(())
}
