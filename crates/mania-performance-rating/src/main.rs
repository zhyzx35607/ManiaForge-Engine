use mania_performance_rating::{Accuracy, Modifier, ScoreInput, ScoreReport};
use serde::Serialize;
use std::{env, error::Error, fs, process::ExitCode};

const MAX_SWEEP_POINTS: usize = 10_001;

#[derive(Clone)]
enum SweepParameter {
    StarRating,
    Accuracy,
    Density,
    Chord,
    Jack,
    DifficultyExponent,
    DensityWeight,
    ChordWeight,
    JackWeight,
    ObjectScale,
    ScoreMultiplier,
    SkillComponent(String),
    SkillWeight(String),
}

impl SweepParameter {
    fn parse(value: &str) -> Result<Self, String> {
        if let Some(name) = value.strip_prefix("skill-component:") {
            return Self::named(name, Self::SkillComponent);
        }
        if let Some(name) = value.strip_prefix("skill-weight:") {
            return Self::named(name, Self::SkillWeight);
        }
        match value {
            "star-rating" => Ok(Self::StarRating),
            "accuracy" | "score" | "score-fraction" => Ok(Self::Accuracy),
            "density" => Ok(Self::Density),
            "chord" => Ok(Self::Chord),
            "jack" => Ok(Self::Jack),
            "difficulty-exponent" => Ok(Self::DifficultyExponent),
            "density-weight" => Ok(Self::DensityWeight),
            "chord-weight" => Ok(Self::ChordWeight),
            "jack-weight" => Ok(Self::JackWeight),
            "object-scale" => Ok(Self::ObjectScale),
            "score-multiplier" => Ok(Self::ScoreMultiplier),
            _ => Err(format!(
                "unknown sweep parameter {value:?}; expected accuracy, star-rating, density, chord, jack, difficulty-exponent, density-weight, chord-weight, jack-weight, object-scale, score-multiplier, skill-component:NAME, or skill-weight:NAME"
            )),
        }
    }

    fn named(name: &str, constructor: fn(String) -> Self) -> Result<Self, String> {
        if name.trim().is_empty() {
            return Err("skill component and weight sweep names must not be empty".into());
        }
        Ok(constructor(name.to_owned()))
    }

    fn name(&self) -> String {
        match self {
            Self::StarRating => "star-rating".into(),
            Self::Accuracy => "accuracy".into(),
            Self::Density => "density".into(),
            Self::Chord => "chord".into(),
            Self::Jack => "jack".into(),
            Self::DifficultyExponent => "difficulty-exponent".into(),
            Self::DensityWeight => "density-weight".into(),
            Self::ChordWeight => "chord-weight".into(),
            Self::JackWeight => "jack-weight".into(),
            Self::ObjectScale => "object-scale".into(),
            Self::ScoreMultiplier => "score-multiplier".into(),
            Self::SkillComponent(name) => format!("skill-component:{name}"),
            Self::SkillWeight(name) => format!("skill-weight:{name}"),
        }
    }

    fn set(&self, input: &mut ScoreInput, value: f64) {
        match self {
            Self::StarRating => input.chart.star_rating = value,
            Self::Accuracy => {}
            Self::Density => input.chart.density = value,
            Self::Chord => input.chart.chord = value,
            Self::Jack => input.chart.jack = value,
            Self::DifficultyExponent => input.profile.difficulty_exponent = value,
            Self::DensityWeight => input.profile.density_weight = value,
            Self::ChordWeight => input.profile.chord_weight = value,
            Self::JackWeight => input.profile.jack_weight = value,
            Self::ObjectScale => input.profile.object_scale = value,
            Self::ScoreMultiplier => input.modifiers.push(Modifier::ScoreMultiplier(value)),
            Self::SkillComponent(name) => {
                input.chart.skill_components.insert(name.clone(), value);
            }
            Self::SkillWeight(name) => {
                input.profile.skill_weights.insert(name.clone(), value);
            }
        }
    }
}

#[derive(Serialize)]
struct SweepRow {
    parameter: String,
    value: f64,
    report: ScoreReport,
}

fn main() -> ExitCode {
    match run(env::args().skip(1).collect()) {
        Ok(json) => {
            println!("{json}");
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("mania-performance-rating: {error}");
            ExitCode::FAILURE
        }
    }
}

fn run(args: Vec<String>) -> Result<String, Box<dyn Error>> {
    match args.first().map(String::as_str) {
        Some("score") if args.len() == 2 => {
            let input = read_input(&args[1])?;
            serde_json::to_string_pretty(&input.calculate()?).map_err(Into::into)
        }
        Some("--synthetic") if args.len() == 1 => {
            let input: ScoreInput =
                serde_json::from_str(include_str!("../fixtures/synthetic.json"))?;
            serde_json::to_string_pretty(&input.calculate()?).map_err(Into::into)
        }
        Some("sweep") => run_sweep(&args[1..]),
        Some(path) if args.len() == 1 => {
            let input = read_input(path)?;
            serde_json::to_string_pretty(&input.calculate()?).map_err(Into::into)
        }
        _ => Err(usage().into()),
    }
}

fn run_sweep(args: &[String]) -> Result<String, Box<dyn Error>> {
    if args.len() != 4 && args.len() != 9 {
        return Err(usage().into());
    }
    let input_path = args.first().ok_or_else(usage)?;
    let base_input = read_input(input_path)?;
    if args.len() == 4 {
        // Preserve the original positional sweep, which varied star rating.
        let start = parse_number(&args[1], "START")?;
        let end = parse_number(&args[2], "END")?;
        let step = parse_number(&args[3], "STEP")?;
        let reports = generate_sweep(base_input, SweepParameter::StarRating, start, end, step)?
            .into_iter()
            .map(|row| row.report)
            .collect::<Vec<_>>();
        return serde_json::to_string_pretty(&reports).map_err(Into::into);
    }

    let (parameter, start, end, step) = parse_named_sweep(&args[1..])?;
    let rows = generate_sweep(base_input, parameter, start, end, step)?;
    serde_json::to_string_pretty(&rows).map_err(Into::into)
}

fn parse_named_sweep(args: &[String]) -> Result<(SweepParameter, f64, f64, f64), Box<dyn Error>> {
    if args.len() != 8
        || args[0] != "--parameter"
        || args[2] != "--start"
        || args[4] != "--end"
        || args[6] != "--step"
    {
        return Err(usage().into());
    }
    Ok((
        SweepParameter::parse(&args[1])?,
        parse_number(&args[3], "START")?,
        parse_number(&args[5], "END")?,
        parse_number(&args[7], "STEP")?,
    ))
}

fn generate_sweep(
    base_input: ScoreInput,
    parameter: SweepParameter,
    start: f64,
    end: f64,
    step: f64,
) -> Result<Vec<SweepRow>, Box<dyn Error>> {
    if !start.is_finite() || !end.is_finite() || !step.is_finite() || step <= 0.0 || start > end {
        return Err(
            "sweep requires finite START <= END and a finite STEP greater than zero".into(),
        );
    }
    let intervals = (end - start) / step;
    if !intervals.is_finite() || intervals >= MAX_SWEEP_POINTS as f64 {
        return Err(format!("sweep is limited to {MAX_SWEEP_POINTS} points").into());
    }
    let interval_count = (intervals + f64::EPSILON * intervals.abs().max(1.0) * 8.0).floor();
    let mut rows = Vec::with_capacity(interval_count as usize + 1);
    for index in 0..=interval_count as usize {
        let value = (start + index as f64 * step).min(end);
        rows.push(SweepRow {
            parameter: parameter.name(),
            value,
            report: parameter.calculate(&base_input, value)?,
        });
    }
    Ok(rows)
}

impl SweepParameter {
    fn calculate(&self, input: &ScoreInput, value: f64) -> Result<ScoreReport, Box<dyn Error>> {
        if matches!(self, Self::Accuracy) {
            return input
                .calculate_for_accuracy(Accuracy::new(value)?)
                .map_err(Into::into);
        }
        let mut input = input.clone();
        self.set(&mut input, value);
        input.calculate().map_err(Into::into)
    }
}

fn read_input(path: &str) -> Result<ScoreInput, Box<dyn Error>> {
    Ok(serde_json::from_slice(&fs::read(path)?)?)
}

fn parse_number(value: &str, label: &str) -> Result<f64, Box<dyn Error>> {
    value
        .parse::<f64>()
        .map_err(|error| format!("invalid {label} {value:?}: {error}").into())
}

fn usage() -> &'static str {
    "usage: mania-performance-rating score INPUT.json | mania-performance-rating INPUT.json | mania-performance-rating sweep INPUT.json START END STEP | mania-performance-rating sweep INPUT.json --parameter PARAMETER --start START --end END --step STEP | mania-performance-rating --synthetic"
}
