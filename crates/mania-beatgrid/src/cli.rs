use crate::{
    propose, verify_small_optimizer, BeatGridError, BeatJump, PlanConfig, Rational, TimingMap,
};
use mania_parser::{Chart, HitObject, TimingPoint};
use serde::Serialize;
use std::{collections::BTreeMap, env, error::Error, fs, io::Read, time::Instant};

const USAGE: &str = "usage: beatgrid <inspect|propose|verify|bench> [options] [chart.json]\n\nCommands:\n  inspect       Convert chart timestamps to exact beat positions\n  propose       Serialize a bounded repair plan without changing the chart\n  verify        Compare the dynamic program with the exhaustive oracle\n  bench         Benchmark planning on a synthetic chart\n\nCharts use mania-parser JSON. Requests may wrap a chart with config and beat_jumps.\n";

#[derive(Serialize)]
struct InspectEvent {
    object_index: usize,
    start_ms: i64,
    end_ms: i64,
    start_beat: Rational,
    end_beat: Rational,
    is_hold: bool,
}

#[derive(Serialize)]
struct InspectReport {
    schema_version: u32,
    object_count: usize,
    tempo_boundaries_ms: Vec<Rational>,
    beat_jump_times_ms: Vec<Rational>,
    events: Vec<InspectEvent>,
}

#[derive(Serialize)]
struct VerifyReport {
    schema_version: u32,
    oracle: &'static str,
    cases: usize,
    seed: u64,
    max_notes: usize,
    assignments_per_case_limit: usize,
    passed: bool,
}

#[derive(Serialize)]
struct BenchReport {
    schema_version: u32,
    notes: usize,
    iterations: usize,
    elapsed_ms: f64,
    plans_per_second: f64,
    final_cost: i128,
}

struct Request {
    chart: Chart,
    config: PlanConfig,
    beat_jumps: Vec<BeatJump>,
}

pub fn run(forced_command: Option<&str>) -> Result<(), Box<dyn Error>> {
    let mut args = env::args().skip(1).collect::<Vec<_>>();
    let command = match forced_command {
        Some(command) => command.to_owned(),
        None if args
            .first()
            .is_some_and(|value| value == "--help" || value == "-h") =>
        {
            println!("{USAGE}");
            return Ok(());
        }
        None => {
            if args.is_empty() {
                println!("{USAGE}");
                return Ok(());
            }
            args.remove(0)
        }
    };
    if args.iter().any(|value| value == "--help" || value == "-h") {
        println!("{USAGE}");
        return Ok(());
    }
    match command.as_str() {
        "inspect" => run_inspect(&args),
        "propose" => run_propose(&args),
        "verify" => run_verify(&args),
        "bench" => run_bench(&args),
        _ => Err(format!("unknown beat-grid command '{command}'\n{USAGE}").into()),
    }
}

fn run_inspect(args: &[String]) -> Result<(), Box<dyn Error>> {
    let input = input_value(args, 8)?;
    let request = parse_request(input)?;
    let timing_map = TimingMap::from_chart(
        &request.chart,
        &request.beat_jumps,
        Rational::from_i64(request.config.global_offset_ms),
    )?;
    let events = request
        .chart
        .hit_objects
        .iter()
        .enumerate()
        .map(|(object_index, object)| {
            Ok(InspectEvent {
                object_index,
                start_ms: object.time,
                end_ms: object.end_time,
                start_beat: timing_map.time_to_beat(Rational::from_i64(object.time))?,
                end_beat: timing_map.time_to_beat(Rational::from_i64(object.end_time))?,
                is_hold: object.is_hold,
            })
        })
        .collect::<Result<Vec<_>, BeatGridError>>()?;
    let report = InspectReport {
        schema_version: 1,
        object_count: events.len(),
        tempo_boundaries_ms: timing_map.tempo_boundaries(),
        beat_jump_times_ms: timing_map.discontinuity_times(),
        events,
    };
    print_json(&report)
}

fn run_propose(args: &[String]) -> Result<(), Box<dyn Error>> {
    let input = input_value(args, 10)?;
    let request = parse_request(input)?;
    let plan = propose(&request.chart, &request.beat_jumps, &request.config)?;
    print_json(&plan)
}

fn run_verify(args: &[String]) -> Result<(), Box<dyn Error>> {
    let options = parse_options(args)?;
    let seed = parse_option(&options, "--seed", 1_u64)?;
    let cases = parse_option(&options, "--cases", 100_usize)?;
    let max_notes = parse_option(&options, "--max-notes", 10_usize)?;
    let assignment_limit = parse_option(&options, "--max-assignments", 100_000_usize)?;
    if max_notes == 0 || max_notes > crate::oracle::MAX_ORACLE_NOTES {
        return Err(format!(
            "--max-notes must be between 1 and {}",
            crate::oracle::MAX_ORACLE_NOTES
        )
        .into());
    }
    if options
        .get("--oracle")
        .is_some_and(|value| value != "exhaustive")
    {
        return Err("--oracle currently supports only 'exhaustive'".into());
    }
    if options.keys().any(|key| {
        ![
            "--seed",
            "--cases",
            "--max-notes",
            "--max-assignments",
            "--oracle",
        ]
        .contains(&key.as_str())
    }) {
        return Err("unknown verify option".into());
    }
    let mut rng = Random(seed);
    let mut passed = true;
    for case_index in 0..cases {
        let notes = 1 + (rng.next() as usize % max_notes);
        let chart = synthetic_chart(notes, &mut rng, false);
        let config = verification_config();
        if !verify_small_optimizer(&chart, &[], &config, assignment_limit)? {
            eprintln!("optimizer mismatch in case {case_index} with {notes} notes");
            passed = false;
            break;
        }
    }
    let report = VerifyReport {
        schema_version: 1,
        oracle: "exhaustive",
        cases,
        seed,
        max_notes,
        assignments_per_case_limit: assignment_limit,
        passed,
    };
    print_json(&report)?;
    if passed {
        Ok(())
    } else {
        Err("dynamic-program output differed from exhaustive oracle".into())
    }
}

fn run_bench(args: &[String]) -> Result<(), Box<dyn Error>> {
    let options = parse_options(args)?;
    if options
        .keys()
        .any(|key| !["--notes", "--iterations"].contains(&key.as_str()))
    {
        return Err("unknown bench option".into());
    }
    let notes = parse_option(&options, "--notes", 100_usize)?;
    let iterations = parse_option(&options, "--iterations", 10_usize)?;
    let mut rng = Random(29);
    let chart = synthetic_chart(notes, &mut rng, true);
    let config = PlanConfig {
        max_candidates_per_chord: 32,
        ..PlanConfig::default()
    };
    let started = Instant::now();
    let mut final_cost = 0_i128;
    for _ in 0..iterations {
        final_cost = propose(&chart, &[], &config)?.objective.total;
    }
    let elapsed = started.elapsed();
    let seconds = elapsed.as_secs_f64();
    print_json(&BenchReport {
        schema_version: 1,
        notes,
        iterations,
        elapsed_ms: seconds * 1000.0,
        plans_per_second: iterations as f64 / seconds.max(f64::MIN_POSITIVE),
        final_cost,
    })
}

fn input_value(args: &[String], default_notes: usize) -> Result<serde_json::Value, Box<dyn Error>> {
    if let Some(option) = args.iter().find(|arg| arg.starts_with("--")) {
        return Err(format!("unexpected option '{option}'").into());
    }
    let path = args
        .iter()
        .find(|arg| arg.as_str() == "-" || !arg.starts_with('-'));
    match path {
        Some(path) if path == "-" => {
            let mut input = String::new();
            std::io::stdin().read_to_string(&mut input)?;
            Ok(serde_json::from_str(&input)?)
        }
        Some(path) => Ok(serde_json::from_str(&fs::read_to_string(path)?)?),
        None => Ok(serde_json::to_value(synthetic_chart(
            default_notes,
            &mut Random(29),
            true,
        ))?),
    }
}

fn parse_request(value: serde_json::Value) -> Result<Request, Box<dyn Error>> {
    let chart_value = value.get("chart").cloned().unwrap_or_else(|| value.clone());
    let chart = serde_json::from_value(chart_value)?;
    let config = value
        .get("config")
        .cloned()
        .map(serde_json::from_value)
        .transpose()?
        .unwrap_or_default();
    let beat_jumps = value
        .get("beat_jumps")
        .cloned()
        .map(serde_json::from_value)
        .transpose()?
        .unwrap_or_default();
    Ok(Request {
        chart,
        config,
        beat_jumps,
    })
}

fn parse_options(args: &[String]) -> Result<BTreeMap<String, String>, Box<dyn Error>> {
    let mut options = BTreeMap::new();
    let mut index = 0;
    while index < args.len() {
        let key = args[index].as_str();
        if !key.starts_with("--") {
            return Err(format!("unexpected positional argument '{key}'").into());
        }
        let value = args
            .get(index + 1)
            .ok_or_else(|| format!("{key} requires a value"))?;
        if value.starts_with("--") {
            return Err(format!("{key} requires a value").into());
        }
        if options.insert(key.to_owned(), value.clone()).is_some() {
            return Err(format!("{key} was provided more than once").into());
        }
        index += 2;
    }
    Ok(options)
}

fn parse_option<T>(
    options: &BTreeMap<String, String>,
    key: &str,
    default: T,
) -> Result<T, Box<dyn Error>>
where
    T: std::str::FromStr,
    T::Err: Error + 'static,
{
    options
        .get(key)
        .map(|value| {
            value
                .parse()
                .map_err(|error| Box::new(error) as Box<dyn Error>)
        })
        .unwrap_or(Ok(default))
}

fn print_json(value: &impl Serialize) -> Result<(), Box<dyn Error>> {
    println!("{}", serde_json::to_string_pretty(value)?);
    Ok(())
}

fn verification_config() -> PlanConfig {
    PlanConfig {
        subdivisions_per_beat: vec![1, 2, 4],
        max_displacement_ms: 70,
        max_hold_duration_change_ms: 50,
        displacement_weight: 1,
        subdivision_weight: 2,
        hold_duration_weight: 8,
        global_offset_ms: 0,
        max_candidates_per_chord: 8,
    }
}

fn synthetic_chart(notes: usize, rng: &mut Random, include_holds: bool) -> Chart {
    let mut objects = Vec::with_capacity(notes);
    for index in 0..notes {
        let jitter = (rng.next() % 7) as i64 - 3;
        let transition = if index < 6 {
            index as i64 * 1000 + 63 + jitter
        } else {
            6000 + (index as i64 - 6) * 750 + 47 + jitter
        };
        let is_hold = include_holds && index % 5 == 2;
        objects.push(HitObject {
            time: transition,
            end_time: transition + if is_hold { 1000 } else { 0 },
            column: (index % 4) as u8,
            is_hold,
        });
    }
    Chart {
        version: 1,
        keys: 4,
        timing_points: vec![
            TimingPoint {
                time: 0.0,
                beat_length: 500.0,
                uninherited: true,
            },
            TimingPoint {
                time: 6000.0,
                beat_length: 375.0,
                uninherited: true,
            },
        ],
        hit_objects: objects,
        ..Chart::default()
    }
}

struct Random(u64);

impl Random {
    fn next(&mut self) -> u64 {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        self.0
    }
}
