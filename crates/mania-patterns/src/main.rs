use mania_parser::parse;
use mania_patterns::{classify_with_config_checked, extract_features, ClassifierConfig};
use serde::Serialize;
use std::{
    env, fs,
    io::{self, Read},
};

#[derive(Serialize)]
struct Output<'a> {
    feature_schema_version: u8,
    classification_schema_version: u8,
    features: &'a mania_patterns::ChartFeatures,
    analysis: &'a mania_patterns::Analysis,
    diagnostics: &'a [String],
}

fn main() {
    if let Err(e) = run() {
        eprintln!("mania-patterns: {e}");
        std::process::exit(2);
    }
}
fn run() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = env::args().skip(1);
    let path = args
        .next()
        .ok_or("usage: mania-patterns FILE.osu|CHART.json [--window-ms N] [--overlap]")?;
    let rest: Vec<_> = args.collect();
    let window_ms = rest
        .iter()
        .position(|a| a == "--window-ms")
        .and_then(|i| rest.get(i + 1))
        .map(|v| v.parse::<i64>())
        .transpose()?
        .unwrap_or(500);
    if window_ms <= 0 {
        return Err("--window-ms must be positive".into());
    }
    let mut input = String::new();
    if path == "-" {
        io::stdin().read_to_string(&mut input)?;
    } else {
        input = fs::read_to_string(&path)?;
    }
    let chart = if path.ends_with(".json") || path == "-" {
        serde_json::from_str(&input)?
    } else {
        parse(&input)?
    };
    let features = extract_features(&chart, window_ms);
    let analysis = classify_with_config_checked(
        &chart,
        &ClassifierConfig {
            window_ms,
            overlap: rest.iter().any(|arg| arg == "--overlap"),
            ..ClassifierConfig::default()
        },
    )?;
    let output = Output {
        feature_schema_version: mania_patterns::FEATURE_SCHEMA_VERSION,
        classification_schema_version: mania_patterns::CLASSIFICATION_SCHEMA_VERSION,
        features: &features,
        analysis: &analysis,
        diagnostics: &chart.warnings,
    };
    println!("{}", serde_json::to_string(&output)?);
    Ok(())
}
