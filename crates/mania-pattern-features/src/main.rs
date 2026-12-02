use mania_parser::parse_report;
use mania_pattern_features::{extract, extract_events, ExtractionConfig, NoteEvent, NoteKind};
use serde::Deserialize;
use std::{
    env, fs,
    io::{self, Read},
};

fn main() {
    if let Err(error) = run() {
        eprintln!("mania-pattern-features: {error}");
        std::process::exit(2);
    }
}

fn run() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = env::args().skip(1);
    let path = args.next();
    let config = match args.next() {
        Some(json) => serde_json::from_str::<ExtractionConfig>(&json)?,
        None => ExtractionConfig::default(),
    };
    let (input, source) = match path {
        Some(path) => (fs::read_to_string(&path)?, path),
        None => {
            let mut input = String::new();
            io::stdin().read_to_string(&mut input)?;
            (input, "stdin".into())
        }
    };
    let report = if input.trim_start().starts_with('{') {
        let chart: JsonChart = serde_json::from_str(&input)?;
        if chart.keys != config.lane_count {
            return Err(format!(
                "configured lane_count {} does not match chart lane count {}",
                config.lane_count, chart.keys
            )
            .into());
        }
        let events: Vec<_> = chart
            .hit_objects
            .into_iter()
            .enumerate()
            .map(|(source_offset, object)| {
                let kind = match object.kind.as_deref() {
                    Some("mine") => NoteKind::Mine,
                    Some("hold") => NoteKind::Hold,
                    Some("tap") => NoteKind::Tap,
                    None if object.is_hold == Some(true) => NoteKind::Hold,
                    None => NoteKind::Tap,
                    Some(other) => return Err(format!("unsupported note kind {other:?}")),
                };
                Ok(NoteEvent {
                    time: object.time,
                    end_time: object.end_time.unwrap_or(object.time),
                    lane: object.column,
                    kind,
                    source_offset,
                })
            })
            .collect::<Result<_, String>>()?;
        extract_events(&events, &config, source, chart.warnings)?
    } else {
        let parsed = parse_report(&input);
        let Some(chart) = parsed.chart else {
            return Err(format!(
                "chart parse failed: {}",
                serde_json::to_string(&parsed.diagnostics)?
            )
            .into());
        };
        extract(&chart, &config, source)?
    };
    println!("{}", serde_json::to_string(&report)?);
    Ok(())
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct JsonChart {
    keys: u8,
    hit_objects: Vec<JsonObject>,
    warnings: Vec<String>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct JsonObject {
    time: i64,
    end_time: Option<i64>,
    column: u8,
    is_hold: Option<bool>,
    kind: Option<String>,
}
