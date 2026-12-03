use mania_replay_analysis::{
    analyze_with_config, parse_chart_json, parse_replay_json, Action, AnalysisConfig, HitWindows,
    JsonChart, JsonObject, Replay, ReplayEvent, MAX_JSON_BYTES,
};
use serde::{Deserialize, Serialize};
use std::{env, fs::File, io::Read, process::ExitCode};

const MAX_FIXTURE_OBJECTS: usize = 20_000;

#[derive(Debug, Serialize)]
struct CliDiagnostic {
    schema_version: u32,
    source: String,
    message: String,
}

impl CliDiagnostic {
    fn new(source: &str, message: impl Into<String>) -> Self {
        Self {
            schema_version: 1,
            source: source.into(),
            message: message.into(),
        }
    }
}

#[derive(Debug, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct ConfigFile {
    schema_version: u32,
    windows: ConfigWindows,
    histogram_bin_width_ms: u32,
}

impl Default for ConfigFile {
    fn default() -> Self {
        Self {
            schema_version: 1,
            windows: ConfigWindows::default(),
            histogram_bin_width_ms: 10,
        }
    }
}

impl From<ConfigFile> for AnalysisConfig {
    fn from(config: ConfigFile) -> Self {
        Self {
            windows: HitWindows {
                great_ms: config.windows.great_ms,
                good_ms: config.windows.good_ms,
                ok_ms: config.windows.ok_ms,
            },
            histogram_bin_width_ms: config.histogram_bin_width_ms,
        }
    }
}

#[derive(Debug, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct ConfigWindows {
    great_ms: i64,
    good_ms: i64,
    ok_ms: i64,
}

impl Default for ConfigWindows {
    fn default() -> Self {
        let windows = HitWindows::default();
        Self {
            great_ms: windows.great_ms,
            good_ms: windows.good_ms,
            ok_ms: windows.ok_ms,
        }
    }
}

fn main() -> ExitCode {
    match run() {
        Ok(json) => {
            println!("{json}");
            ExitCode::SUCCESS
        }
        Err(error) => {
            let json =
                serde_json::to_string(&error).expect("diagnostic values always serialize to JSON");
            eprintln!("{json}");
            ExitCode::FAILURE
        }
    }
}

fn run() -> Result<String, CliDiagnostic> {
    let args: Vec<String> = env::args().collect();
    match args.get(1).map(String::as_str) {
        Some("inspect") if args.len() == 3 => {
            let replay_bytes = read_bounded(&args[2], "replay")?;
            let replay = parse_replay_json(&replay_bytes).map_err(|error| {
                CliDiagnostic::new("replay", format!("replay: {}: {error}", args[2]))
            })?;
            encode_json(&replay)
        }
        Some("analyze") if args.len() == 4 || args.len() == 5 => {
            analyze_files(&args[2], &args[3], args.get(4).map(String::as_str))
        }
        Some("fixture") if args.len() == 5 => {
            let mode = &args[2];
            validate_fixture_mode(mode)?;
            let seed = args[3].parse::<u64>().map_err(|error| {
                CliDiagnostic::new(
                    "cli",
                    format!("invalid fixture seed '{}': {error}", args[3]),
                )
            })?;
            let count = parse_fixture_count(&args[4])?;
            encode_json(&fixture(mode, seed, count))
        }
        Some("analyze-fixture") if args.len() == 4 => {
            let mode = &args[2];
            validate_fixture_mode(mode)?;
            let count = parse_fixture_count(&args[3])?;
            analyze_generated_fixture(mode, count)
        }
        _ => Err(CliDiagnostic::new("cli", usage())),
    }
}

fn analyze_files(
    chart_path: &str,
    replay_path: &str,
    config_path: Option<&str>,
) -> Result<String, CliDiagnostic> {
    let chart_bytes = read_bounded(chart_path, "chart")?;
    let chart = parse_chart_json(&chart_bytes)
        .map_err(|error| CliDiagnostic::new("chart", format!("chart: {chart_path}: {error}")))?;

    let replay_bytes = read_bounded(replay_path, "replay")?;
    let replay = if replay_path.ends_with(".mfr") {
        let text = std::str::from_utf8(&replay_bytes).map_err(|error| {
            CliDiagnostic::new(
                "replay",
                format!("replay: {replay_path}: invalid UTF-8: {error}"),
            )
        })?;
        mania_replay_analysis::parse_mfr1(text)
    } else {
        parse_replay_json(&replay_bytes)
    }
    .map_err(|error| CliDiagnostic::new("replay", format!("replay: {replay_path}: {error}")))?;

    let config = match config_path {
        Some(path) => parse_config(path)?,
        None => AnalysisConfig::default(),
    };
    let report = analyze_with_config(&chart.into(), &replay, config)
        .map_err(|error| CliDiagnostic::new("analysis", format!("analysis: {error}")))?;
    encode_json(&report)
}

fn parse_config(path: &str) -> Result<AnalysisConfig, CliDiagnostic> {
    let input = read_bounded(path, "config")?;
    let config: ConfigFile = serde_json::from_slice(&input).map_err(|error| {
        CliDiagnostic::new("config", format!("config: {path}: malformed JSON: {error}"))
    })?;
    if config.schema_version != 1 {
        return Err(CliDiagnostic::new(
            "config",
            format!(
                "config: {path}: unsupported schema_version {}",
                config.schema_version
            ),
        ));
    }
    if config.windows.great_ms < 0
        || config.windows.good_ms < config.windows.great_ms
        || config.windows.ok_ms < config.windows.good_ms
    {
        return Err(CliDiagnostic::new(
            "config",
            format!("config: {path}: hit windows must be nonnegative and ordered"),
        ));
    }
    if config.histogram_bin_width_ms == 0 {
        return Err(CliDiagnostic::new(
            "config",
            format!("config: {path}: histogram_bin_width_ms must be positive"),
        ));
    }
    Ok(config.into())
}

fn read_bounded(path: &str, kind: &str) -> Result<Vec<u8>, CliDiagnostic> {
    let file = File::open(path)
        .map_err(|error| CliDiagnostic::new(kind, format!("{kind}: {path}: {error}")))?;
    let mut input = Vec::new();
    file.take(MAX_JSON_BYTES as u64 + 1)
        .read_to_end(&mut input)
        .map_err(|error| CliDiagnostic::new(kind, format!("{kind}: {path}: {error}")))?;
    if input.len() > MAX_JSON_BYTES {
        return Err(CliDiagnostic::new(
            kind,
            format!("{kind}: {path}: input exceeds {MAX_JSON_BYTES} byte limit"),
        ));
    }
    Ok(input)
}

fn parse_fixture_count(value: &str) -> Result<usize, CliDiagnostic> {
    let count = value.parse::<usize>().map_err(|error| {
        CliDiagnostic::new(
            "cli",
            format!("invalid fixture object count '{value}': {error}"),
        )
    })?;
    if count > MAX_FIXTURE_OBJECTS {
        return Err(CliDiagnostic::new(
            "cli",
            format!("fixture object count must be at most {MAX_FIXTURE_OBJECTS}"),
        ));
    }
    Ok(count)
}

fn validate_fixture_mode(mode: &str) -> Result<(), CliDiagnostic> {
    if matches!(
        mode,
        "perfect"
            | "early"
            | "late"
            | "offset"
            | "miss"
            | "hold"
            | "simultaneous"
            | "duplicate-press"
            | "reordered-event"
            | "malformed"
    ) {
        Ok(())
    } else {
        Err(CliDiagnostic::new(
            "cli",
            "fixture mode must be perfect, early, late, offset, miss, hold, simultaneous, duplicate-press, reordered-event, or malformed",
        ))
    }
}

fn analyze_generated_fixture(mode: &str, count: usize) -> Result<String, CliDiagnostic> {
    let generated = fixture(mode, 1, count);
    let chart_bytes = serde_json::to_vec(&generated["chart"]).map_err(|error| {
        CliDiagnostic::new(
            "fixture",
            format!("fixture chart serialization failed: {error}"),
        )
    })?;
    let chart = parse_chart_json(&chart_bytes)
        .map_err(|error| CliDiagnostic::new("fixture", format!("fixture chart: {error}")))?;
    let replay_bytes = serde_json::to_vec(&generated["replay"]).map_err(|error| {
        CliDiagnostic::new(
            "fixture",
            format!("fixture replay serialization failed: {error}"),
        )
    })?;
    let replay = parse_replay_json(&replay_bytes)
        .map_err(|error| CliDiagnostic::new("replay", format!("replay: fixture: {error}")))?;
    let report = analyze_with_config(&chart.into(), &replay, AnalysisConfig::default())
        .map_err(|error| CliDiagnostic::new("analysis", format!("fixture analysis: {error}")))?;
    encode_json(&report)
}

fn fixture(mode: &str, seed: u64, count: usize) -> serde_json::Value {
    let mut state = seed;
    let mut objects = Vec::with_capacity(count);
    let mut events = Vec::with_capacity(count.saturating_mul(2));
    for index in 0..count {
        state = state
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        let time = if mode == "simultaneous" {
            500 + (index / 4) as i64 * 180
        } else {
            500 + index as i64 * 180
        };
        let lane = if mode == "simultaneous" {
            (index % 4) as u8
        } else {
            ((state >> 32) % 4) as u8
        };
        let is_hold = mode == "hold";
        objects.push(JsonObject {
            time_ms: time,
            column: lane,
            end_time_ms: is_hold.then_some(time + 60),
        });
        if mode != "miss" {
            let press_time = time
                + match mode {
                    "early" => -8,
                    "late" | "offset" => 8,
                    _ => 0,
                };
            events.push(ReplayEvent {
                time_ms: press_time,
                column: lane,
                action: Action::Down,
            });
            events.push(ReplayEvent {
                time_ms: if is_hold { time + 60 } else { press_time },
                column: lane,
                action: Action::Up,
            });
        }
    }
    if mode == "duplicate-press" && count > 0 {
        let lane = objects[count - 1].column;
        let time = objects[count - 1].time_ms + 30;
        events.push(ReplayEvent {
            time_ms: time,
            column: lane,
            action: Action::Down,
        });
        events.push(ReplayEvent {
            time_ms: time,
            column: lane,
            action: Action::Up,
        });
    }
    if matches!(mode, "reordered-event" | "malformed") && events.len() >= 2 {
        let last = events.len() - 1;
        events.swap(0, last);
    }
    if mode == "malformed" && events.is_empty() {
        events.push(ReplayEvent {
            time_ms: 0,
            column: 0,
            action: Action::Up,
        });
    }
    serde_json::json!({
        "schema_version": 1,
        "chart": JsonChart { keys: 4, objects },
        "replay": Replay { keys: 4, events },
    })
}

fn encode_json(value: &impl serde::Serialize) -> Result<String, CliDiagnostic> {
    serde_json::to_string_pretty(value).map_err(|error| {
        CliDiagnostic::new(
            "serialization",
            format!("JSON serialization failed: {error}"),
        )
    })
}

fn usage() -> &'static str {
    "usage: mania-replay-analysis analyze CHART.json REPLAY.json|REPLAY.mfr [CONFIG.json] | inspect REPLAY.json | fixture MODE SEED OBJECTS | analyze-fixture MODE OBJECTS"
}
