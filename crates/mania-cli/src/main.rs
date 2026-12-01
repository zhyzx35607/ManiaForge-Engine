use mania_difficulty::{calculate, estimate, estimate_with_timing, DifficultyConfig};
use mania_generator::{convert_osu, generate, BeatGrid, Constraints, UnsupportedPolicy};
use mania_parser::{parse, Chart};
use mania_rating::{rate, ChartFeatures, RatingConfig, ReplayInput};
use mania_timing::{TimingMap, TimingPoint};
use serde::Serialize;
use std::{env, fs};

mod audio;

#[derive(Serialize)]
struct BatchResult<'a> {
    file: &'a str,
    keys: u8,
    objects: usize,
    star_rating: f64,
    pp: f64,
}

fn main() {
    if let Err(error) = run() {
        eprintln!("maniaforge: {error}");
        std::process::exit(2);
    }
}

fn run() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = env::args().collect();
    if args.len() < 3 {
        return Err("usage: maniaforge difficulty FILE.osu|FILE.json [--json] | maniaforge difficulty --synthetic sparse|dense|chords|jacks [--json] | inspect|sr|pp FILE.osu [--json] | batch-scan [--json] FILE.osu... | audio FILE.wav [--json] | bench [OBJECTS] | generate GRID.json [--output FILE.osu] | convert FILE.osu [--drop-unsupported] [--output FILE.osu]".into());
    }
    if args[1] == "difficulty" {
        let chart = if args.get(2).map(String::as_str) == Some("--synthetic") {
            synthetic_chart(args.get(3).map(String::as_str).unwrap_or("alternating"))?
        } else {
            read_chart(&args[2])?
        };
        let config = DifficultyConfig::default();
        let mut result = if args.iter().any(|value| value == "--timing-aware") {
            let points = chart
                .timing_points
                .iter()
                .filter_map(|point| {
                    point.bpm().map(|bpm| TimingPoint::Tempo {
                        time_ms: point.time,
                        beat_length_ms: 60000.0 / bpm,
                    })
                })
                .collect::<Vec<_>>();
            let timing =
                TimingMap::build(&points).map_err(|error| format!("timing map: {error}"))?;
            estimate_with_timing(&chart, &timing, &config)
                .map_err(|error| format!("difficulty: {error}"))?
        } else {
            estimate(&chart, &config).map_err(|error| format!("difficulty: {error}"))?
        };
        result.diagnostics.extend(
            chart
                .warnings
                .iter()
                .map(|warning| format!("parse_warning: {warning}")),
        );
        println!("{}", serde_json::to_string_pretty(&result)?);
        return Ok(());
    }
    if args[1] == "rating" {
        let chart = if args.get(2).map(String::as_str) == Some("--synthetic") {
            synthetic_chart(args.get(3).map(String::as_str).unwrap_or("alternating"))?
        } else {
            read_chart(&args[2])?
        };
        let accuracy = args
            .iter()
            .position(|arg| arg == "--accuracy")
            .and_then(|i| args.get(i + 1))
            .map(|s| s.parse())
            .transpose()?
            .unwrap_or(1.0);
        let replay = ReplayInput {
            accuracy,
            max_combo: chart.hit_objects.len() as u64,
            misses: 0,
        };
        let result = rate(
            &ChartFeatures::from(&chart),
            &replay,
            &RatingConfig::default(),
        )
        .map_err(|e| format!("rating: {e}"))?;
        println!("{}", serde_json::to_string_pretty(&result)?);
        return Ok(());
    }
    if args[1] == "bench" {
        let count = args
            .get(2)
            .and_then(|value| value.parse::<usize>().ok())
            .unwrap_or(10000);
        let mut source =
            String::from("[General]\nMode:3\n[Difficulty]\nCircleSize:4\n[HitObjects]\n");
        for index in 0..count {
            source.push_str(&format!("64,192,{},1,0\n", index * 100));
        }
        let chart = parse(&source)?;
        println!(
            "generated {count} objects; {:.3} stars",
            calculate(&chart).star_rating
        );
        return Ok(());
    }
    if args[1] == "batch-scan" {
        return batch_scan(&args[2..]);
    }
    if args[1] == "audio" {
        if args.len() != 3 && !(args.len() == 4 && args[3] == "--json") {
            return Err("usage: maniaforge audio FILE.wav [--json]".into());
        }
        return audio::run(&args[2]);
    }
    if args[1] == "generate" {
        let grid: BeatGrid = serde_json::from_str(&fs::read_to_string(&args[2])?)?;
        let mut constraints = Constraints::default();
        if let Ok(seed) = env::var("MANIAFORGE_SEED") {
            constraints.seed = seed.parse()?;
        }
        if let Ok(keys) = env::var("MANIAFORGE_KEYS") {
            constraints.keys = keys.parse()?;
        }
        if let Ok(density) = env::var("MANIAFORGE_DENSITY") {
            constraints.notes_per_beat = density.parse()?;
        }
        let (chart, report) =
            generate(&grid, &constraints).map_err(|e| format!("generation: {e}"))?;
        let output = option(&args[3..], "--output").unwrap_or("-");
        let encoded = mania_parser::serialize(&chart);
        if output == "-" {
            print!("{encoded}");
        } else {
            fs::write(output, encoded)?;
        }
        eprintln!("{}", serde_json::to_string(&report)?);
        return Ok(());
    }
    if args[1] == "convert" {
        let input = fs::read_to_string(&args[2])?;
        let policy = if args.iter().any(|v| v == "--drop-unsupported") {
            UnsupportedPolicy::Drop
        } else {
            UnsupportedPolicy::Reject
        };
        let report = convert_osu(&input, policy).map_err(|e| format!("conversion: {e}"))?;
        let output = option(&args[3..], "--output").unwrap_or("-");
        let encoded = mania_parser::serialize(&report.chart);
        if output == "-" {
            print!("{encoded}");
        } else {
            fs::write(output, encoded)?;
        }
        eprintln!("{}", serde_json::to_string(&report.dropped_events)?);
        return Ok(());
    }
    let path = &args[2];
    let chart = read_chart(path)?;
    let difficulty = calculate(&chart);
    match args[1].as_str() {
        "inspect" if args.iter().any(|value| value == "--json") => {
            println!("{}", serde_json::to_string_pretty(&chart)?)
        }
        "inspect" => println!(
            "{} [{}K] · {} objects · {} timing points",
            chart.metadata.title,
            chart.keys,
            chart.hit_objects.len(),
            chart.timing_points.len()
        ),
        "sr" => println!("{:.4}", difficulty.star_rating),
        "pp" => println!("{:.2}", difficulty.pp),
        _ => return Err("unknown command".into()),
    }
    Ok(())
}

fn synthetic_chart(name: &str) -> Result<Chart, Box<dyn std::error::Error>> {
    let (keys, pattern, step, count): (u8, &[usize], usize, usize) = match name {
        "sparse" => (4, &[0, 1, 2, 3], 600, 32),
        "dense" => (4, &[0, 1, 2, 3], 80, 64),
        "jacks" => (4, &[0], 120, 64),
        "chords" => (4, &[0], 160, 64),
        "alternating" => (4, &[0, 1, 2, 3], 160, 64),
        _ => return Err("synthetic chart must be sparse, dense, chords, or jacks".into()),
    };
    let mut source = format!(
        "osu file format v14\n[General]\nMode:3\n[Difficulty]\nCircleSize:{keys}\n[HitObjects]\n"
    );
    for index in 0..count {
        let time = index * step;
        let lane = pattern[index % pattern.len()];
        let x = ((lane * 512) / usize::from(keys)) + (256 / usize::from(keys));
        source.push_str(&format!("{x},192,{time},1,0\n"));
        if name == "chords" {
            let other = (lane + 2) % usize::from(keys);
            let other_x = ((other * 512) / usize::from(keys)) + (256 / usize::from(keys));
            source.push_str(&format!("{other_x},192,{time},1,0\n"));
        }
    }
    Ok(parse(&source)?)
}

fn option<'a>(args: &'a [String], name: &str) -> Option<&'a str> {
    args.iter()
        .position(|arg| arg == name)
        .and_then(|index| args.get(index + 1))
        .map(String::as_str)
}

fn read_chart(path: &str) -> Result<Chart, Box<dyn std::error::Error>> {
    let input = fs::read_to_string(path)?;
    if input.trim_start().starts_with('{') {
        Ok(serde_json::from_str(&input)?)
    } else {
        Ok(parse(&input)?)
    }
}

fn batch_scan(args: &[String]) -> Result<(), Box<dyn std::error::Error>> {
    let json = args.iter().any(|value| value == "--json");
    let files: Vec<_> = args
        .iter()
        .filter(|value| value.as_str() != "--json")
        .collect();
    if files.is_empty() {
        return Err("batch-scan requires at least one .osu file".into());
    }
    let mut rows = Vec::with_capacity(files.len());
    for file in &files {
        let chart = read_chart(file)?;
        let difficulty = calculate(&chart);
        rows.push(BatchResult {
            file,
            keys: chart.keys,
            objects: chart.hit_objects.len(),
            star_rating: difficulty.star_rating,
            pp: difficulty.pp,
        });
    }
    if json {
        println!("{}", serde_json::to_string_pretty(&rows)?);
    } else {
        println!("file,keys,objects,sr,pp");
        for row in rows {
            println!(
                "{},{},{},{:.4},{:.2}",
                csv_field(row.file),
                row.keys,
                row.objects,
                row.star_rating,
                row.pp
            );
        }
    }
    Ok(())
}

fn csv_field(value: &str) -> String {
    if value.contains([',', '"', '\n', '\r']) {
        format!("\"{}\"", value.replace('"', "\"\""))
    } else {
        value.to_owned()
    }
}
