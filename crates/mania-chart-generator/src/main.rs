use mania_chart_generator::{generate, GenerationRequest};
use std::{
    env, fs,
    io::{self, Read},
};

fn main() {
    if let Err(error) = run() {
        eprintln!("mania-chart-generator: {error}");
        std::process::exit(2);
    }
}

fn run() -> Result<(), Box<dyn std::error::Error>> {
    let input = match env::args().nth(1).as_deref() {
        Some("-") | None => {
            let mut value = String::new();
            io::stdin().read_to_string(&mut value)?;
            value
        }
        Some(path) => fs::read_to_string(path)?,
    };
    let request: GenerationRequest = serde_json::from_str(&input)?;
    if request.schema_version != 1 {
        return Err("request schema_version must be 1".into());
    }
    let output = generate(&request)?;
    println!("{}", serde_json::to_string_pretty(&output)?);
    Ok(())
}
