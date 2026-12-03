use mania_chart_semantics::{
    validate, NormalizedChart, NoteEvent, NoteKind, SourceRef, TimingEvent, ValidationConfig,
    ValidationReport,
};
use serde::{Deserialize, Serialize};
use std::{error::Error, io};

#[derive(Deserialize)]
struct ValidationRequest {
    chart: NormalizedChart,
    #[serde(default)]
    config: ValidationConfig,
}

#[derive(Serialize)]
struct DemoResult<'a> {
    fixture: &'a str,
    report: ValidationReport,
}

fn main() {
    if let Err(error) = run() {
        eprintln!("{error}");
        std::process::exit(2);
    }
}

fn run() -> Result<(), Box<dyn Error>> {
    let mut arguments = std::env::args().skip(1);
    match arguments.next().as_deref() {
        None | Some("--demo") => {
            if arguments.next().is_some() {
                return Err("usage: mania-chart-semantics [--demo | --stdin | --help]".into());
            }
            let results = demo_results()?;
            println!("{}", serde_json::to_string_pretty(&results)?);
        }
        Some("--help") | Some("-h") => {
            if arguments.next().is_some() {
                return Err("usage: mania-chart-semantics [--demo | --help]".into());
            }
            println!("Usage: mania-chart-semantics [--demo | --stdin | --help]\nRead a JSON request from stdin with `chart` and optional `config` fields.\nRun with --demo to emit valid, warning-only, and invalid synthetic chart reports.");
        }
        Some("--stdin") => {
            if arguments.next().is_some() {
                return Err("usage: mania-chart-semantics [--demo | --stdin | --help]".into());
            }
            let request: ValidationRequest = serde_json::from_reader(io::stdin().lock())?;
            let report = validate(&request.chart, &request.config)?;
            println!("{}", serde_json::to_string_pretty(&report)?);
        }
        Some(argument) => {
            return Err(
                format!("unknown argument {argument}; use --demo, --stdin, or --help").into(),
            );
        }
    }
    Ok(())
}

fn demo_results() -> Result<Vec<DemoResult<'static>>, Box<dyn Error>> {
    let config = ValidationConfig {
        max_notes_per_window: 2,
        ..ValidationConfig::default()
    };
    let valid = NormalizedChart {
        lane_count: 4,
        timing_points: vec![timing("valid-timing", 0.0, 500.0, 2)],
        notes: vec![
            tap("valid-note-0", 0.0, 0, 6),
            tap("valid-note-1", 500.0, 1, 7),
        ],
    };
    let recoverable = NormalizedChart {
        lane_count: 4,
        timing_points: vec![
            timing("recoverable-timing-0", 0.0, 500.0, 2),
            timing("recoverable-timing-1", 2_000.0, 100.0, 3),
        ],
        notes: vec![
            tap("recoverable-note-0", 100.0, 0, 8),
            tap("recoverable-note-1", 200.0, 1, 9),
            tap("recoverable-note-2", 300.0, 2, 10),
        ],
    };
    let invalid = NormalizedChart {
        lane_count: 2,
        timing_points: vec![timing("invalid-timing", 0.0, -500.0, 2)],
        notes: vec![tap("invalid-lane", -1.0, 2, 12)],
    };

    Ok(vec![
        DemoResult {
            fixture: "valid",
            report: validate(&valid, &config)?,
        },
        DemoResult {
            fixture: "recoverable",
            report: validate(&recoverable, &config)?,
        },
        DemoResult {
            fixture: "invalid",
            report: validate(&invalid, &config)?,
        },
    ])
}

fn timing(id: &str, time_ms: f64, beat_length_ms: f64, line: usize) -> TimingEvent {
    TimingEvent {
        time_ms,
        beat_length_ms,
        uninherited: true,
        source: SourceRef::at(id, line, 1),
    }
}

fn tap(id: &str, time_ms: f64, lane: u8, line: usize) -> NoteEvent {
    NoteEvent {
        time_ms,
        end_time_ms: time_ms,
        lane,
        kind: NoteKind::Tap,
        source: SourceRef::at(id, line, 1),
    }
}
