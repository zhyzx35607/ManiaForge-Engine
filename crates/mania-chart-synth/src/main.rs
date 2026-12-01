use mania_chart_synth::{generate, Request};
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
    let input = match env::args().nth(1).as_deref() {
        Some("-") | None => {
            let mut value = String::new();
            io::stdin().read_to_string(&mut value)?;
            value
        }
        Some(path) => fs::read_to_string(path)?,
    };
    let request: Request = serde_json::from_str(&input)?;
    let output = generate(&request).map_err(io::Error::other)?;
    println!("{}", serde_json::to_string_pretty(&output)?);
    Ok(())
}
