use mania_generator::GenerationRequest;
use std::{
    env,
    io::{self, Read},
    process,
};

fn main() {
    if let Err(error) = run() {
        eprintln!("mania-generator: {error}");
        process::exit(2);
    }
}

fn run() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = env::args().collect();
    if args.len() != 2 || args[1] != "generate" {
        return Err("usage: mania-generator generate < request.json".into());
    }
    let mut input = String::new();
    io::stdin().read_to_string(&mut input)?;
    let request: GenerationRequest = serde_json::from_str(&input)?;
    let result = request.generate().map_err(io::Error::other)?;
    let validation = mania_validation::validate(
        &result.chart,
        &mania_validation::ValidationConfig::default(),
    );
    if !validation.findings.is_empty() {
        return Err(format!(
            "generated chart has {} structural validation finding(s)",
            validation.findings.len()
        )
        .into());
    }
    let bytes = serde_json::to_vec_pretty(&result)?;
    println!("{}", String::from_utf8(bytes)?);
    Ok(())
}
