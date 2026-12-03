use mania_chart_canonicalizer::CanonicalChart;
use mania_difficulty_rating::{rate_chart, rate_strain, CalibrationProfile, StrainConfig};
use std::{env, fs};

const USAGE: &str = "usage: mania-difficulty-rating CHART.json [--profile PROFILE.json | --strain [--strain-config CONFIG.json]]";

fn main() {
    if let Err(error) = run() {
        eprintln!("mania-difficulty-rating: {error}");
        std::process::exit(2);
    }
}

fn run() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = env::args().skip(1);
    let chart_path = args.next().ok_or(USAGE)?;
    let mut profile_path = None;
    let mut strain_config_path = None;
    let mut strain_mode = false;

    while let Some(argument) = args.next() {
        match argument.as_str() {
            "--profile" => {
                if profile_path.is_some() {
                    return Err("--profile may only be specified once".into());
                }
                profile_path = Some(args.next().ok_or("--profile requires a file path")?);
            }
            "--strain" => strain_mode = true,
            "--strain-config" => {
                if strain_config_path.is_some() {
                    return Err("--strain-config may only be specified once".into());
                }
                strain_config_path =
                    Some(args.next().ok_or("--strain-config requires a file path")?);
                strain_mode = true;
            }
            _ => return Err(USAGE.into()),
        }
    }

    if strain_mode && profile_path.is_some() {
        return Err("--profile and --strain options cannot be combined".into());
    }

    let chart: CanonicalChart = serde_json::from_slice(&fs::read(chart_path)?)?;
    if strain_mode {
        let config = match strain_config_path {
            Some(path) => serde_json::from_slice::<StrainConfig>(&fs::read(path)?)?,
            None => StrainConfig::default(),
        };
        let report = rate_strain(&chart, &config)?;
        println!("{}", serde_json::to_string_pretty(&report)?);
    } else {
        let profile = match profile_path {
            Some(path) => serde_json::from_slice::<CalibrationProfile>(&fs::read(path)?)?,
            None => CalibrationProfile::default(),
        };
        let report = rate_chart(&chart, &profile)?;
        println!("{}", serde_json::to_string_pretty(&report)?);
    }
    Ok(())
}
