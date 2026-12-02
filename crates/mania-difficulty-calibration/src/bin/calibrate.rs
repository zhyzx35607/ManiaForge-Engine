use mania_difficulty_calibration::{calibrate, CalibrationProfile, FeatureInput};
use std::{env, fs, process};

fn run() -> Result<(), String> {
    let mut args = env::args().skip(1);
    let path = args
        .next()
        .ok_or("usage: calibrate <features.json> [--compare]")?;
    let compare = args.next().as_deref() == Some("--compare");
    if args.next().is_some() {
        return Err("unexpected argument".into());
    }
    let input: FeatureInput = serde_json::from_slice(&fs::read(path).map_err(|e| e.to_string())?)
        .map_err(|e| e.to_string())?;
    let balanced = CalibrationProfile::balanced();
    let mut profiles = vec![balanced.clone()];
    if compare {
        let mut movement = balanced;
        movement.name = "movement-focused".into();
        movement.version = 2;
        movement.weights = [0.20, 0.40, 0.20, 0.20];
        profiles.push(movement);
    }
    let reports = calibrate(&input, &profiles)?;
    println!(
        "{}",
        serde_json::to_string_pretty(&reports).map_err(|e| e.to_string())?
    );
    Ok(())
}
fn main() {
    if let Err(error) = run() {
        eprintln!("{error}");
        process::exit(2);
    }
}
