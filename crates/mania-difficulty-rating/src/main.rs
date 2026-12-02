use mania_chart_canonicalizer::CanonicalChart;
use mania_difficulty_rating::{rate_chart, CalibrationProfile};
use std::{env, fs};

fn main() {
    if let Err(error) = run() {
        eprintln!("mania-difficulty-rating: {error}");
        std::process::exit(2);
    }
}
fn run() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = env::args().collect();
    if args.len() < 2 {
        return Err("usage: mania-difficulty-rating CHART.json [--profile PROFILE.json]".into());
    }
    let chart: CanonicalChart = serde_json::from_slice(&fs::read(&args[1])?)?;
    let profile = if let Some(path) = args
        .windows(2)
        .find(|w| w[0] == "--profile")
        .map(|w| w[1].as_str())
    {
        serde_json::from_slice::<CalibrationProfile>(&fs::read(path)?)?
    } else {
        CalibrationProfile::default()
    };
    let report = rate_chart(&chart, &profile)?;
    println!("{}", serde_json::to_string_pretty(&report)?);
    Ok(())
}
