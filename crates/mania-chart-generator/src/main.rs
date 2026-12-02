use mania_chart_generator::{generate, generate_candidates, EvidenceRequest, GenerationRequest};
use std::{
    env, fs,
    io::{self, Read},
};

fn main() {
    if let Err(error) = run() {
        match error {
            CliError::Generation(error) => {
                let (kind, message) = match error {
                    mania_chart_generator::GenerationError::InvalidSpec(message) => {
                        ("invalid_spec", message)
                    }
                    mania_chart_generator::GenerationError::Infeasible(message) => {
                        ("infeasible", message)
                    }
                    mania_chart_generator::GenerationError::InvalidChart(message) => {
                        ("invalid_chart", message)
                    }
                };
                println!(
                    "{}",
                    serde_json::json!({
                        "schema_version": 1,
                        "diagnostic": { "kind": kind, "message": message }
                    })
                );
            }
            CliError::Other(error) => eprintln!("mania-chart-generator: {error}"),
        }
        std::process::exit(2);
    }
}

enum CliError {
    Generation(mania_chart_generator::GenerationError),
    Other(Box<dyn std::error::Error>),
}

impl From<std::io::Error> for CliError {
    fn from(error: std::io::Error) -> Self {
        Self::Other(Box::new(error))
    }
}

impl From<serde_json::Error> for CliError {
    fn from(error: serde_json::Error) -> Self {
        Self::Other(Box::new(error))
    }
}

fn run() -> Result<(), CliError> {
    let input = match env::args().nth(1).as_deref() {
        Some("-") | None => {
            let mut value = String::new();
            io::stdin().read_to_string(&mut value)?;
            value
        }
        Some(path) => fs::read_to_string(path)?,
    };
    let started = std::time::Instant::now();
    let value: serde_json::Value = serde_json::from_str(&input)?;
    let output = if value.get("onsets").is_some() {
        let request: EvidenceRequest = serde_json::from_value(value)?;
        if request.schema_version != 1 {
            return Err(std::io::Error::other("request schema_version must be 1").into());
        }
        serde_json::to_string_pretty(&generate_candidates(&request).map_err(CliError::Generation)?)?
    } else {
        let request: GenerationRequest = serde_json::from_value(value)?;
        if request.schema_version != 1 {
            return Err(std::io::Error::other("request schema_version must be 1").into());
        }
        let generated = generate(&request).map_err(CliError::Generation)?;
        if env::args().any(|arg| arg == "--osu") {
            let canonical = mania_chart_convert::CanonicalChart::from_chart(
                generated.chart.clone(),
                mania_chart_convert::Format::Json,
                Vec::new(),
            );
            mania_chart_convert::export(&canonical, mania_chart_convert::Format::Osu)
                .map_err(|error| CliError::Other(Box::new(error)))?
        } else {
            serde_json::to_string_pretty(&generated)?
        }
    };
    println!("{output}");
    if output.contains("\"rejections\"") {
        let generated: mania_chart_generator::CandidateOutput = serde_json::from_str(&output)?;
        eprintln!(
            "generation_ms={:.3} events_per_second={:.1} candidates={} accepted={} rejected={} holds={} chords={} output_bytes={} violations={}",
            started.elapsed().as_secs_f64() * 1000.0,
            generated.chart.hit_objects.len() as f64 / started.elapsed().as_secs_f64().max(f64::MIN_POSITIVE),
            generated.metrics.candidate_count,
            generated.metrics.accepted_count,
            generated.metrics.rejected_count,
            generated.metrics.hold_count,
            generated.metrics.chord_count,
            generated.metrics.output_bytes,
            generated.validation.violations.len(),
        );
    }
    Ok(())
}
