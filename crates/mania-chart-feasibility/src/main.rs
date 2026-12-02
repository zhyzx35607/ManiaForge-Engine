use mania_chart_feasibility::{analyze, ChartInput, ConstraintProfile};
use serde::Deserialize;
use std::{env, fs};

#[derive(Deserialize)]
struct Request {
    chart: ChartInput,
    #[serde(default)]
    profile: Option<ConstraintProfile>,
}

fn main() {
    if let Err(error) = run() {
        eprintln!("mania-chart-feasibility: {error}");
        std::process::exit(2);
    }
}

fn run() -> Result<(), Box<dyn std::error::Error>> {
    let path = env::args()
        .nth(1)
        .ok_or("usage: mania-chart-feasibility INPUT.json")?;
    let request: Request = serde_json::from_str(&fs::read_to_string(path)?)?;
    let profile = request.profile.unwrap_or_default();
    let report = analyze(&request.chart, &profile)?;
    println!("{}", serde_json::to_string_pretty(&report)?);
    if !report.valid {
        std::process::exit(1);
    }
    Ok(())
}
