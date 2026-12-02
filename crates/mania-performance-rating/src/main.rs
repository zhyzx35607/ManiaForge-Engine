use mania_performance_rating::{ChartDifficulty, ReplayJudgements, ScoreInput};
use std::{env, fs, process::ExitCode};

fn main() -> ExitCode {
    let args = env::args().collect::<Vec<_>>();
    if args.get(1).map(String::as_str) == Some("sweep") {
        return match (|| -> Result<(), Box<dyn std::error::Error>> {
            let mut input: ScoreInput = serde_json::from_slice(&fs::read(&args[2])?)?;
            let (start, end, step) = (
                args[3].parse::<f64>()?,
                args[4].parse::<f64>()?,
                args[5].parse::<f64>()?,
            );
            if args.len() != 6 || !step.is_finite() || step <= 0.0 || start > end {
                return Err(
                    "usage: mania-performance-rating sweep INPUT.json START END STEP".into(),
                );
            }
            let mut rows = Vec::new();
            let mut difficulty = start;
            while difficulty <= end + step * 1e-10 {
                input.chart.star_rating = difficulty;
                rows.push(input.calculate()?);
                difficulty += step;
            }
            println!("{}", serde_json::to_string_pretty(&rows)?);
            Ok(())
        })() {
            Ok(()) => ExitCode::SUCCESS,
            Err(e) => {
                eprintln!("sweep error: {e}");
                ExitCode::FAILURE
            }
        };
    }
    let input = match args.get(1).map(String::as_str) {
        Some("--synthetic") if args.len() == 2 => ScoreInput {
            schema_version: 1,
            chart: ChartDifficulty {
                object_count: 100,
                star_rating: 3.0,
                density: 2.0,
                chord: 1.0,
                jack: 0.5,
            },
            replay: ReplayJudgements {
                marvelous: 90,
                perfect: 6,
                great: 3,
                good: 1,
                ok: 0,
                miss: 0,
            },
            profile: Default::default(),
            modifiers: vec![],
        },
        Some(path) if args.len() == 2 => match fs::read(path)
            .and_then(|bytes| serde_json::from_slice(&bytes).map_err(std::io::Error::other))
        {
            Ok(input) => input,
            Err(error) => {
                eprintln!("input error: {error}");
                return ExitCode::FAILURE;
            }
        },
        _ => {
            eprintln!("usage: mania-performance-rating <INPUT.json|--synthetic>");
            return ExitCode::FAILURE;
        }
    };
    match input.calculate() {
        Ok(report) => {
            println!(
                "{}",
                serde_json::to_string_pretty(&report).expect("serialize report")
            );
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("score input error: {error}");
            ExitCode::FAILURE
        }
    }
}
