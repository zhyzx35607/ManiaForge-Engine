use mania_parser::Chart;
use mania_pattern_analysis::{analyze, Config, MAX_JSONL_LINE_BYTES};
use std::io::{self, BufRead, Write};

fn main() {
    if let Err(error) = run() {
        eprintln!("mania-pattern-analysis: {error}");
        std::process::exit(2);
    }
}
fn run() -> Result<(), Box<dyn std::error::Error>> {
    let stdin = io::stdin();
    let mut stdout = io::BufWriter::new(io::stdout().lock());
    for (line_no, line) in stdin.lock().lines().enumerate() {
        let line = line?;
        let result = if line.len() > MAX_JSONL_LINE_BYTES {
            Err("JSONL record exceeds 16 MiB limit".to_owned())
        } else {
            #[derive(serde::Deserialize)]
            struct Record {
                chart: Chart,
                #[serde(default)]
                config: Config,
            }
            match serde_json::from_str::<Record>(&line) {
                Ok(record) => analyze(&record.chart, &record.config),
                Err(e) => Err(format!("invalid JSON: {e}")),
            }
        };
        let output = match result {
            Ok(report) => serde_json::json!({"ok":true,"summary":report.summary,"report":report}),
            Err(error) => serde_json::json!({"ok":false,"error":error,"line":line_no+1}),
        };
        serde_json::to_writer(&mut stdout, &output)?;
        stdout.write_all(b"\n")?;
    }
    stdout.flush()?;
    Ok(())
}
