use mania_difficulty::{
    analyze_events, calculate, estimate, estimate_with_timing, ChartEvent, DifficultyConfig,
    EngineConfig, EventChart,
};
use mania_generator::{convert_osu, generate, BeatGrid, Constraints, UnsupportedPolicy};
use mania_parser::{parse, Chart};
use mania_rating::{rate, ChartFeatures, RatingConfig, ReplayInput};
use mania_timing::{TimingMap, TimingPoint};
use serde::Serialize;
use std::{env, fs};

mod audio;

const HELP: &str = "ManiaForge Engine 谱面工具\n\n用法：maniaforge <命令> [参数]\n\n命令：\n  inspect FILE.osu [--json]                         查看谱面摘要\n  sr FILE.osu                                      计算星级难度\n  pp FILE.osu                                      计算表现值\n  difficulty FILE.osu [--json] [--timing-aware]    分析谱面难度\n  difficulty --synthetic NAME [--json]            分析示例谱面\n  difficulty explain FILE.osu                     查看难度组成\n  difficulty compare FIRST.osu SECOND.osu          比较两张谱面\n  rating FILE.osu [--accuracy 比例]                计算表现评级\n  score --synthetic [--json]                       计算示例成绩\n  batch-scan [--json] FILE.osu...                  批量扫描谱面\n  audio FILE.wav [--json]                          分析音频\n  bench [物件数]                                   运行解析基准\n  generate GRID.json [--output FILE.osu]           从节拍网格生成谱面\n  convert FILE.osu [--drop-unsupported] [--output FILE.osu]\n                                                  转换谱面格式\n  arrange FILE.osu --preset gentle|easy --output FILE.osu\n                                                  调整谱面难度\n\n选项：\n  -h, --help                                       显示此帮助信息\n  --json                                           以 JSON 输出\n";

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
    if args.len() == 1 || args[1..].iter().any(|arg| arg == "-h" || arg == "--help") {
        print!("{HELP}");
        return Ok(());
    }
    if args.get(1).map(String::as_str) == Some("score") {
        if args.get(2).map(String::as_str) != Some("--synthetic") || args.len() > 4 {
            return Err("用法：maniaforge score --synthetic [--json]".into());
        }
        let input = mania_performance_rating::ScoreInput {
            schema_version: 1,
            chart: mania_performance_rating::ChartDifficulty {
                object_count: 100,
                star_rating: 3.0,
                density: 2.0,
                chord: 1.0,
                jack: 0.5,
                skill_components: Default::default(),
            },
            replay: mania_performance_rating::ReplayJudgements {
                marvelous: 90,
                perfect: 6,
                great: 3,
                good: 1,
                ok: 0,
                miss: 0,
            }
            .into(),
            profile: Default::default(),
            modifiers: vec![],
        };
        let report = input.calculate()?;
        println!("{}", serde_json::to_string_pretty(&report)?);
        return Ok(());
    }
    if args.get(1).map(String::as_str) == Some("arrange") {
        return maniaforge_difficulty_arranger::run(&args[2..]);
    }
    if args.len() < 3 {
        return Err("用法：maniaforge <命令> --help 查看命令说明".into());
    }
    if args[1] == "difficulty" {
        if args.get(2).map(String::as_str) == Some("explain") {
            if args.len() != 4 {
                return Err("用法：maniaforge difficulty explain FILE.osu".into());
            }
            let report = analyze_events(
                &event_chart(&read_chart(&args[3])?),
                &EngineConfig::default(),
            )?;
            println!("{}", serde_json::to_string_pretty(&report)?);
            return Ok(());
        }
        if args.get(2).map(String::as_str) == Some("compare") {
            if args.len() != 5 {
                return Err("用法：maniaforge difficulty compare FIRST.osu SECOND.osu".into());
            }
            let first = event_chart(&read_chart(&args[3])?);
            let second = event_chart(&read_chart(&args[4])?);
            let config = EngineConfig::default();
            let first_report = analyze_events(&first, &config)?;
            let second_report = analyze_events(&second, &config)?;
            #[derive(Serialize)]
            struct Comparison {
                schema_version: u32,
                algorithm: &'static str,
                first: mania_difficulty::DifficultyReport,
                second: mania_difficulty::DifficultyReport,
                rating_delta: f64,
            }
            println!(
                "{}",
                serde_json::to_string_pretty(&Comparison {
                    schema_version: 1,
                    algorithm: "maniaforge-event-comparison-v1",
                    rating_delta: second_report.star_rating - first_report.star_rating,
                    first: first_report,
                    second: second_report
                })?
            );
            return Ok(());
        }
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
            return Err("用法：maniaforge audio FILE.wav [--json]".into());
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

fn event_chart(chart: &Chart) -> EventChart {
    EventChart {
        lanes: chart.keys,
        events: chart
            .hit_objects
            .iter()
            .map(|object| {
                if object.is_hold {
                    ChartEvent::Hold {
                        start_ms: object.time,
                        end_ms: object.end_time,
                        lane: object.column,
                    }
                } else {
                    ChartEvent::Note {
                        time_ms: object.time,
                        lane: object.column,
                    }
                }
            })
            .collect(),
    }
}

fn synthetic_chart(name: &str) -> Result<Chart, Box<dyn std::error::Error>> {
    let (keys, pattern): (u8, &[usize]) = match name {
        "alternating" => (4, &[0, 1, 2, 3]),
        "jacks" => (4, &[0, 0, 1, 1]),
        "chords" => (4, &[0, 1, 0, 1]),
        _ => return Err("synthetic chart must be alternating, jacks, or chords".into()),
    };
    let mut source = format!(
        "osu file format v14\n[General]\nMode:3\n[Difficulty]\nCircleSize:{keys}\n[HitObjects]\n"
    );
    for index in 0..64usize {
        let time = (index / pattern.len()) * 160;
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
    Ok(parse(&fs::read_to_string(path)?)?)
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
