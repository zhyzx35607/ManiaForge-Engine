use mania_chart_canonicalizer::normalize_json;
use mania_strain_rating::{rate_canonical, StrainConfig};
use std::{env, fs};

fn main() {
    if let Err(error) = run() {
        eprintln!("mania-strain-rating: {error}");
        std::process::exit(2);
    }
}
fn run() -> Result<(), Box<dyn std::error::Error>> {
    let args = env::args().collect::<Vec<_>>();
    if args.len() < 2 {
        return Err("usage: mania-strain-rating CHART.json [--config CONFIG.json]".into());
    }
    let input = fs::read_to_string(&args[1])?;
    let chart = normalize_json(&input)?.chart;
    let config = if let Some(path) = args
        .windows(2)
        .find(|w| w[0] == "--config")
        .map(|w| w[1].as_str())
    {
        serde_json::from_slice::<StrainConfig>(&fs::read(path)?)?
    } else {
        StrainConfig::default()
    };
    let report = rate_canonical(&chart, &config)?;
    if let Some(path) = args
        .windows(2)
        .find(|w| w[0] == "--compare")
        .map(|w| w[1].as_str())
    {
        let profiles: Vec<StrainConfig> = serde_json::from_slice(&fs::read(path)?)?;
        let comparisons = profiles
            .iter()
            .map(|profile| rate_canonical(&chart, profile))
            .collect::<Result<Vec<_>, _>>()?;
        println!(
            "{}",
            serde_json::to_string_pretty(&serde_json::json!({
                "schema_version": 1,
                "baseline": report,
                "profiles": comparisons,
            }))?
        );
    } else {
        println!("{}", serde_json::to_string_pretty(&report)?);
    }
    Ok(())
}
