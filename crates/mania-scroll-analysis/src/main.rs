use mania_parser::{Chart, HitObject, Metadata, TimingPoint};
use mania_scroll_analysis::{Analysis, DensityConfig, MAX_JSON_BYTES};
use serde::Deserialize;
use std::{env, fs, time::Instant};

#[derive(Default, Deserialize)]
#[serde(default)]
struct Input {
    chart: Chart,
    density: DensityConfig,
}

fn main() {
    if let Err(error) = run() {
        eprintln!("mania-scroll-analysis: {error}");
        std::process::exit(2);
    }
}

fn run() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<_> = env::args().collect();
    match args.get(1).map(String::as_str) {
        Some("--fixture") if args.len() == 2 => {
            println!("{}", serde_json::to_string_pretty(&synthetic_chart(256))?);
        }
        Some("--benchmark") if args.len() <= 3 => {
            let count = args
                .get(2)
                .map(|value| value.parse::<usize>())
                .transpose()?
                .unwrap_or(100_000);
            benchmark(count)?;
        }
        Some("--help") => {
            println!(
                "usage: mania-scroll-analysis CHART.json | --fixture | --benchmark [NOTE_COUNT]"
            );
        }
        Some(path) if args.len() == 2 => {
            let bytes = if path == "-" {
                use std::io::Read;
                let mut input = Vec::new();
                std::io::stdin()
                    .take((MAX_JSON_BYTES + 1) as u64)
                    .read_to_end(&mut input)?;
                input
            } else {
                let metadata = fs::metadata(path)?;
                if metadata.len() > MAX_JSON_BYTES as u64 {
                    return Err("JSON input exceeds byte limit".into());
                }
                fs::read(path)?
            };
            if bytes.len() > MAX_JSON_BYTES {
                return Err("JSON input exceeds byte limit".into());
            }
            let value: serde_json::Value = serde_json::from_slice(&bytes)?;
            let (chart, density) = if value.get("chart").is_some() {
                let input: Input = serde_json::from_value(value)?;
                (input.chart, input.density)
            } else {
                (
                    serde_json::from_value::<Chart>(value)?,
                    DensityConfig::default(),
                )
            };
            let analysis = Analysis::build_with_density(&chart, density)?;
            println!("{}", serde_json::to_string_pretty(&analysis)?);
        }
        _ => {
            return Err(
                "usage: mania-scroll-analysis CHART.json | --fixture | --benchmark [NOTE_COUNT]"
                    .into(),
            )
        }
    }
    Ok(())
}

fn benchmark(count: usize) -> Result<(), Box<dyn std::error::Error>> {
    let chart = synthetic_chart(count);
    let start = Instant::now();
    let analysis = Analysis::build(&chart)?;
    let elapsed = start.elapsed();
    let notes_per_second = count as f64 / elapsed.as_secs_f64();
    println!(
        "{}",
        serde_json::json!({
            "schema_version": 1,
            "benchmark": "scroll-analysis-throughput",
            "note_count": count,
            "region_count": analysis.regions.len(),
            "density_window_count": analysis.density_windows.len(),
            "elapsed_micros": elapsed.as_micros(),
            "notes_per_second": notes_per_second
        })
    );
    Ok(())
}

fn synthetic_chart(count: usize) -> Chart {
    let timing_points = vec![
        TimingPoint {
            time: 0.0,
            beat_length: 500.0,
            uninherited: true,
        },
        TimingPoint {
            time: 8_000.0,
            beat_length: -50.0,
            uninherited: false,
        },
        TimingPoint {
            time: 16_000.0,
            beat_length: 375.0,
            uninherited: true,
        },
    ];
    let hit_objects = (0..count)
        .map(|index| {
            let time = (index as i64).saturating_mul(125);
            let is_hold = index % 8 == 0;
            HitObject {
                time,
                end_time: if is_hold {
                    time.saturating_add(750)
                } else {
                    time
                },
                column: (index % 4) as u8,
                is_hold,
            }
        })
        .collect();
    Chart {
        version: 14,
        keys: 4,
        metadata: Metadata {
            title: "Synthetic scroll benchmark".into(),
            artist: "ManiaForge".into(),
            creator: "mania-scroll-analysis".into(),
            version: "fixture".into(),
            source: String::new(),
        },
        timing_points,
        hit_objects,
        warnings: Vec::new(),
    }
}
