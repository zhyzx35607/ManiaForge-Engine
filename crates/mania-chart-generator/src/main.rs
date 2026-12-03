use mania_chart_generator::{generate, generate_candidates, EvidenceRequest, GenerationRequest};
use std::collections::{HashMap, HashSet};
use std::{
    env, fs,
    io::{self, Read},
    str::FromStr,
};

const USAGE: &str = "usage:\n  mania-chart-generator [--osu] [REQUEST.json|-]\n  mania-chart-generator generate --seed N --key-count N --bpm N --duration-beats N [options]\n\nGenerate options:\n  --start-ms N                      Chart start time (default: 0)\n  --subdivisions-per-beat N         Grid resolution (default: 4)\n  --density-min N                   Minimum notes per beat (default: 1)\n  --density-max N                   Maximum notes per beat (default: min(2, grid capacity))\n  --target-density N                Target notes per beat (default: midpoint of density bounds)\n  --max-chord-size N                Largest allowed chord (default: 1)\n  --difficulty-level N              Difficulty from 0 to 10 (default: 5)\n  --minimum-lane-spacing-ms N       Minimum time between notes in a lane (default: 0)\n  --max-lane-repetitions N          Maximum consecutive notes in a lane (default: 0, unlimited)\n  --chord-probability N             Chord policy probability from 0 to 1 (default: 0)\n  --jack-probability N              Jack policy probability from 0 to 1 (default: 0)\n  --hold-probability N              Hold policy probability from 0 to 1 (default: 0)\n  --hold-duration-beats N           Hold length in beats (default: 1)\n  --max-hand-transition N           Maximum lane distance between events\n  --hand-alternation                Alternate between left and right hands\n  --motif-step TICK:CHORD_SIZE      Restrict motif; may be repeated\n  --osu                             Write generated chart as .osu text\n\nWithout --motif-step, each grid tick is a candidate with chord sizes up to --max-chord-size.\n";

fn main() {
    if let Err(error) = run() {
        match error {
            CliError::Generation(error) => {
                let (kind, message) = match error {
                    mania_chart_generator::GenerationError::InvalidSpec(message) => {
                        ("invalid_spec", message)
                    }
                    mania_chart_generator::GenerationError::Infeasible(message) => {
                        ("infeasible", message)
                    }
                    mania_chart_generator::GenerationError::InvalidChart(message) => {
                        ("invalid_chart", message)
                    }
                };
                println!(
                    "{}",
                    serde_json::json!({
                        "schema_version": 1,
                        "diagnostic": { "kind": kind, "message": message }
                    })
                );
            }
            CliError::Other(error) => eprintln!("mania-chart-generator: {error}"),
        }
        std::process::exit(2);
    }
}

enum CliError {
    Generation(mania_chart_generator::GenerationError),
    Other(Box<dyn std::error::Error>),
}

impl From<std::io::Error> for CliError {
    fn from(error: std::io::Error) -> Self {
        Self::Other(Box::new(error))
    }
}

impl From<serde_json::Error> for CliError {
    fn from(error: serde_json::Error) -> Self {
        Self::Other(Box::new(error))
    }
}

fn run() -> Result<(), CliError> {
    let args: Vec<String> = env::args().skip(1).collect();
    if args.first().is_some_and(|arg| arg == "generate") {
        return run_generate_cli(&args[1..]);
    }
    if args.as_slice() == ["--help"] || args.as_slice() == ["-h"] {
        println!("{USAGE}");
        return Ok(());
    }
    let osu = args.iter().any(|arg| arg == "--osu");
    let input_path = args.iter().find(|arg| arg.as_str() != "--osu");
    let input = match input_path.map(String::as_str) {
        Some("-") | None => {
            let mut value = String::new();
            io::stdin().read_to_string(&mut value)?;
            value
        }
        Some(path) => fs::read_to_string(path)?,
    };
    let started = std::time::Instant::now();
    let value: serde_json::Value = serde_json::from_str(&input)?;
    let output = if value.get("onsets").is_some() {
        let request: EvidenceRequest = serde_json::from_value(value)?;
        if request.schema_version != 1 {
            return Err(std::io::Error::other("request schema_version must be 1").into());
        }
        serde_json::to_string_pretty(&generate_candidates(&request).map_err(CliError::Generation)?)?
    } else {
        let request: GenerationRequest = serde_json::from_value(value)?;
        if request.schema_version != 1 {
            return Err(std::io::Error::other("request schema_version must be 1").into());
        }
        let generated = generate(&request).map_err(CliError::Generation)?;
        render_generation(&generated, osu)?
    };
    println!("{output}");
    if output.contains("\"rejections\"") {
        let generated: mania_chart_generator::CandidateOutput = serde_json::from_str(&output)?;
        eprintln!(
            "generation_ms={:.3} events_per_second={:.1} candidates={} accepted={} rejected={} holds={} chords={} output_bytes={} violations={}",
            started.elapsed().as_secs_f64() * 1000.0,
            generated.chart.hit_objects.len() as f64 / started.elapsed().as_secs_f64().max(f64::MIN_POSITIVE),
            generated.metrics.candidate_count,
            generated.metrics.accepted_count,
            generated.metrics.rejected_count,
            generated.metrics.hold_count,
            generated.metrics.chord_count,
            generated.metrics.output_bytes,
            generated.validation.violations.len(),
        );
    }
    Ok(())
}

fn run_generate_cli(args: &[String]) -> Result<(), CliError> {
    if args.is_empty() || args.iter().any(|arg| arg == "--help" || arg == "-h") {
        println!("{USAGE}");
        return Ok(());
    }

    let started = std::time::Instant::now();
    let mut values = HashMap::<String, Vec<String>>::new();
    let mut booleans = HashSet::<String>::new();
    let value_options = [
        "--seed",
        "--key-count",
        "--bpm",
        "--start-ms",
        "--duration-beats",
        "--subdivisions-per-beat",
        "--density-min",
        "--density-max",
        "--target-density",
        "--max-chord-size",
        "--difficulty-level",
        "--minimum-lane-spacing-ms",
        "--max-lane-repetitions",
        "--chord-probability",
        "--jack-probability",
        "--hold-probability",
        "--hold-duration-beats",
        "--max-hand-transition",
        "--motif-step",
    ];
    let repeatable = ["--motif-step"];

    let mut index = 0;
    while index < args.len() {
        let option = args[index].as_str();
        if matches!(option, "--hand-alternation" | "--osu") {
            if !booleans.insert(option.to_owned()) {
                return Err(cli_error(format!("{option} was provided more than once")));
            }
            index += 1;
            continue;
        }
        if !value_options.contains(&option) {
            return Err(cli_error(format!("unknown option '{option}'\n{USAGE}")));
        }
        let value = args
            .get(index + 1)
            .ok_or_else(|| cli_error(format!("{option} requires a value\n{USAGE}")))?;
        if value.starts_with("--") {
            return Err(cli_error(format!("{option} requires a value\n{USAGE}")));
        }
        let entries = values.entry(option.to_owned()).or_default();
        if !repeatable.contains(&option) && !entries.is_empty() {
            return Err(cli_error(format!("{option} was provided more than once")));
        }
        entries.push(value.clone());
        index += 2;
    }

    let seed = required_option::<u64>(&values, "--seed")?;
    let key_count = required_option::<u8>(&values, "--key-count")?;
    let bpm = required_option::<f64>(&values, "--bpm")?;
    let duration_beats = required_option::<u32>(&values, "--duration-beats")?;
    let start_ms = option_or(&values, "--start-ms", 0_i64)?;
    let subdivisions_per_beat = option_or(&values, "--subdivisions-per-beat", 4_u16)?;
    let grid_capacity = usize::from(key_count).saturating_mul(usize::from(subdivisions_per_beat));
    let density_min = option_or(&values, "--density-min", 1_usize)?;
    let density_max = option_or(&values, "--density-max", 2_usize.min(grid_capacity).max(1))?;
    let max_chord_size = option_or(&values, "--max-chord-size", 1_u8)?;
    let mut motif_steps = Vec::new();
    if let Some(raw_steps) = values.get("--motif-step") {
        for raw in raw_steps {
            let (tick, chord) = raw.split_once(':').ok_or_else(|| {
                cli_error(format!(
                    "invalid --motif-step '{raw}'; expected TICK:CHORD_SIZE"
                ))
            })?;
            motif_steps.push(mania_chart_generator::MotifStep {
                subdivision_tick: parse_value("--motif-step tick", tick)?,
                chord_size: parse_value("--motif-step chord size", chord)?,
            });
        }
    } else {
        for tick in 0..subdivisions_per_beat {
            for chord_size in 1..=max_chord_size {
                motif_steps.push(mania_chart_generator::MotifStep {
                    subdivision_tick: tick,
                    chord_size,
                });
            }
        }
    }

    let request = GenerationRequest {
        schema_version: 1,
        seed,
        spec: mania_chart_generator::GenerationSpec {
            schema_version: 1,
            key_count,
            bpm,
            start_ms,
            duration_beats,
            subdivisions_per_beat,
            max_chord_size,
            density_per_beat: mania_chart_generator::DensityConstraint {
                min: density_min,
                max: density_max,
            },
            motifs: vec![mania_chart_generator::Motif {
                name: "cli-pattern".into(),
                steps: motif_steps,
            }],
            target_density: option_or(&values, "--target-density", 0.0_f64)?,
            difficulty: mania_chart_generator::DifficultyProfile {
                level: option_or(&values, "--difficulty-level", 5.0_f64)?,
                minimum_lane_spacing_ms: option_or(&values, "--minimum-lane-spacing-ms", 0_u32)?,
                maximum_lane_repetitions: option_or(&values, "--max-lane-repetitions", 0_u8)?,
            },
            policies: mania_chart_generator::PatternPolicies {
                chord_probability: option_or(&values, "--chord-probability", 0.0_f64)?,
                jack_probability: option_or(&values, "--jack-probability", 0.0_f64)?,
                hand_alternation: booleans.contains("--hand-alternation"),
                hold_probability: option_or(&values, "--hold-probability", 0.0_f64)?,
                hold_duration_beats: option_or(&values, "--hold-duration-beats", 1.0_f64)?,
                maximum_hand_transition: optional_option(&values, "--max-hand-transition")?,
            },
        },
    };
    let generated = generate(&request).map_err(CliError::Generation)?;
    let output = render_generation(&generated, booleans.contains("--osu"))?;
    println!("{output}");
    eprintln!(
        "generation_ms={:.3} seed={} events={} realized_density={:.3} target_density={:.3} constraints=ok",
        started.elapsed().as_secs_f64() * 1000.0,
        generated.summary.seed,
        generated.summary.event_count,
        generated.report.realized_density,
        generated.report.target_density,
    );
    Ok(())
}

fn render_generation(
    generated: &mania_chart_generator::GenerationOutput,
    osu: bool,
) -> Result<String, CliError> {
    if osu {
        let canonical = mania_chart_convert::CanonicalChart::from_chart(
            generated.chart.clone(),
            mania_chart_convert::Format::Json,
            Vec::new(),
        );
        mania_chart_convert::export(&canonical, mania_chart_convert::Format::Osu)
            .map_err(|error| CliError::Other(Box::new(error)))
    } else {
        serde_json::to_string_pretty(generated).map_err(CliError::from)
    }
}

fn required_option<T: FromStr>(
    values: &HashMap<String, Vec<String>>,
    name: &str,
) -> Result<T, CliError> {
    let value = values
        .get(name)
        .and_then(|entries| entries.first())
        .ok_or_else(|| cli_error(format!("missing required option {name}\n{USAGE}")))?;
    parse_value(name, value)
}

fn option_or<T: FromStr>(
    values: &HashMap<String, Vec<String>>,
    name: &str,
    default: T,
) -> Result<T, CliError> {
    values
        .get(name)
        .and_then(|entries| entries.first())
        .map(|value| parse_value(name, value))
        .unwrap_or(Ok(default))
}

fn optional_option<T: FromStr>(
    values: &HashMap<String, Vec<String>>,
    name: &str,
) -> Result<Option<T>, CliError> {
    values
        .get(name)
        .and_then(|entries| entries.first())
        .map(|value| parse_value(name, value))
        .transpose()
}

fn parse_value<T: FromStr>(name: &str, value: &str) -> Result<T, CliError> {
    value
        .parse()
        .map_err(|_| cli_error(format!("invalid value '{value}' for {name}")))
}

fn cli_error(message: String) -> CliError {
    CliError::Other(Box::new(io::Error::new(
        io::ErrorKind::InvalidInput,
        message,
    )))
}
