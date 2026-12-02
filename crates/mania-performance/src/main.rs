use mania_parser::{Chart, HitObject};
use mania_performance::{AnalysisRequest, SCHEMA_VERSION};
use std::{env, fs, process::ExitCode, time::Instant};

fn main() -> ExitCode {
    let args: Vec<String> = env::args().collect();
    match args.get(1).map(String::as_str) {
        Some("analyze") if args.len() == 3 => analyze_file(&args[2]),
        Some("pp") if args.len() == 3 => pp_file(&args[2]),
        Some("benchmark") if args.len() == 2 => benchmark(),
        _ => {
            eprintln!("usage: mania-performance <analyze INPUT.json|pp INPUT.json|benchmark>");
            ExitCode::FAILURE
        }
    }
}

#[derive(serde::Deserialize)]
struct PpRequest {
    schema_version: u32,
    difficulty: mania_performance::DifficultyAttributes,
    score: mania_performance::ScoreAccuracy,
    #[serde(default)]
    model: mania_performance::PpModelConfig,
}

fn pp_file(path: &str) -> ExitCode {
    let result = fs::read(path)
        .map_err(|e| e.to_string())
        .and_then(|bytes| serde_json::from_slice::<PpRequest>(&bytes).map_err(|e| e.to_string()))
        .and_then(|r| {
            if r.schema_version != mania_performance::PP_SCHEMA_VERSION {
                return Err("unsupported schema_version".into());
            }
            mania_performance::calculate_pp(&r.difficulty, &r.score, &r.model)
        });
    match result {
        Ok(result) => {
            println!("{}", serde_json::to_string(&serde_json::json!({"schema_version":mania_performance::PP_SCHEMA_VERSION,"ok":true,"result":result})).unwrap());
            ExitCode::SUCCESS
        }
        Err(error) => {
            println!("{}", serde_json::to_string(&serde_json::json!({"schema_version":mania_performance::PP_SCHEMA_VERSION,"ok":false,"error":error})).unwrap());
            ExitCode::FAILURE
        }
    }
}

fn analyze_file(path: &str) -> ExitCode {
    let result = fs::read(path)
        .map_err(|error| error.to_string())
        .and_then(|bytes| {
            serde_json::from_slice::<AnalysisRequest>(&bytes).map_err(|e| e.to_string())
        })
        .and_then(|input| input.analyze());
    match result {
        Ok(response) => {
            println!(
                "{}",
                serde_json::to_string(&serde_json::json!({"ok":true,"result":response})).unwrap()
            );
            ExitCode::SUCCESS
        }
        Err(message) => {
            println!(
                "{}",
                serde_json::to_string(&serde_json::json!({"ok":false,"error":message})).unwrap()
            );
            ExitCode::FAILURE
        }
    }
}

fn benchmark() -> ExitCode {
    let workloads = [
        ("sparse", 120usize, 240i64),
        ("dense", 2400, 80),
        ("burst_heavy", 1200, 120),
    ];
    let started = Instant::now();
    let mut summaries = Vec::new();
    for (kind, count, spacing) in workloads {
        let mut chart = Chart {
            keys: 4,
            ..Chart::default()
        };
        chart.hit_objects = (0..count)
            .map(|index| {
                let time = if kind == "burst_heavy" {
                    (index / 12) as i64 * spacing + (index % 12) as i64 * 8
                } else {
                    index as i64 * spacing
                };
                HitObject {
                    time,
                    end_time: time,
                    column: ((index / if kind == "burst_heavy" { 3 } else { 1 }) % 4) as u8,
                    is_hold: false,
                }
            })
            .collect();
        let response = AnalysisRequest {
            schema_version: SCHEMA_VERSION,
            chart,
            config: Default::default(),
            hit_statistics: None,
            performance_config: Default::default(),
        }
        .analyze()
        .expect("synthetic benchmark input is valid");
        summaries.push(
            serde_json::json!({"workload":kind,"objects":count,"star_rating":response.star_rating}),
        );
    }
    let output = serde_json::json!({"schema_version":1,"benchmark":"maniaforge-performance-benchmark-v1","workloads":summaries,"elapsed_ms":started.elapsed().as_secs_f64()*1000.0});
    println!("{}", serde_json::to_string(&output).unwrap());
    ExitCode::SUCCESS
}
