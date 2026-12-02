use mania_beatgrid_alignment::{align, AlignmentConfig, AlignmentInput};
use serde::Deserialize;
use std::{
    env, fs,
    io::{self, Read},
};
#[derive(Deserialize)]
struct Request {
    chart_events_ms: Vec<f64>,
    audio_analysis: serde_json::Value,
    #[serde(default)]
    config: AlignmentConfig,
}
fn main() {
    if let Err(e) = run() {
        eprintln!("mania-beatgrid-alignment: {e}");
        std::process::exit(2)
    }
}
fn run() -> Result<(), Box<dyn std::error::Error>> {
    let path = env::args().nth(1);
    let mut data = String::new();
    if let Some(p) = path {
        data = fs::read_to_string(p)?
    } else {
        io::stdin().read_to_string(&mut data)?;
    };
    let req: Request = serde_json::from_str(&data)?;
    let onsets = req
        .audio_analysis
        .get("onsets_chart_ms")
        .and_then(|v| v.as_array())
        .ok_or("audio_analysis must contain onsets_chart_ms")?
        .iter()
        .map(|v| v.as_f64().ok_or("onset values must be numbers"))
        .collect::<Result<Vec<_>, _>>()?;
    let report = align(
        &AlignmentInput {
            chart_events_ms: req.chart_events_ms,
            audio_onsets_ms: onsets,
        },
        &req.config,
    )?;
    println!("{}", serde_json::to_string(&report)?);
    Ok(())
}
