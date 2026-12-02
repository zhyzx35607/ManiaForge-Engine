use mania_chart_synth::{generate, GenerationRequest};
use std::{
    env, fs,
    io::{self, Read},
};

fn main() {
    if let Err(error) = run() {
        eprintln!("mania-chart-synth: {error}");
        std::process::exit(2);
    }
}

fn run() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = env::args().skip(1).collect();
    let osu_output = args.iter().any(|arg| arg == "--format=osu");
    let input_path = args
        .iter()
        .find(|arg| !arg.starts_with("--"))
        .map(String::as_str);
    let input = match input_path {
        Some("-") | None => {
            let mut value = String::new();
            io::stdin().read_to_string(&mut value)?;
            value
        }
        Some(path) => fs::read_to_string(path)?,
    };
    let request: GenerationRequest = serde_json::from_str(&input)?;
    let output = generate(&request).map_err(io::Error::other)?;
    if osu_output {
        print!("{}", mania_parser::serialize(&output.chart));
    } else {
        println!("{}", serde_json::to_string_pretty(&output)?);
    }
    Ok(())
}
