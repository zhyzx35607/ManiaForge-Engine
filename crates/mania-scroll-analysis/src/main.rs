use mania_scroll_analysis::{read_chart, Analysis};
use std::{env, fs};

fn main() {
    if let Err(error) = run() {
        eprintln!("mania-scroll-analysis: {error}");
        std::process::exit(2);
    }
}

fn run() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<_> = env::args().collect();
    if args.len() != 2 {
        return Err("usage: mania-scroll-analysis CHART.json (use - for stdin)".into());
    }
    let chart = if args[1] == "-" {
        read_chart(std::io::stdin().lock())?
    } else {
        read_chart(fs::File::open(&args[1])?)?
    };
    let analysis = Analysis::build(&chart)?;
    println!("{}", serde_json::to_string_pretty(&analysis)?);
    Ok(())
}
