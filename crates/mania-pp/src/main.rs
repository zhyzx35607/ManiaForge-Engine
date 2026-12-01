use mania_pp::CalculationInput;
use std::{env, fs, process::ExitCode};

fn main() -> ExitCode {
    let args: Vec<_> = env::args().collect();
    if args.len() != 3 || args[1] != "calculate" {
        eprintln!("usage: mania-pp calculate INPUT.json");
        return ExitCode::FAILURE;
    }
    let output = match fs::read(&args[2]) {
        Ok(bytes) => match serde_json::from_slice::<CalculationInput>(&bytes) {
            Ok(input) => match input.calculate() {
                Ok(result) => serde_json::json!({"ok": true, "result": result}),
                Err(error) => serde_json::json!({"ok": false, "diagnostics": error.0}),
            },
            Err(error) => {
                serde_json::json!({"ok": false, "diagnostics": [{"code":"invalid_json", "message":error.to_string()}]})
            }
        },
        Err(error) => {
            serde_json::json!({"ok": false, "diagnostics": [{"code":"input_io", "message":error.to_string()}]})
        }
    };
    println!(
        "{}",
        serde_json::to_string(&output).expect("JSON serialization")
    );
    if output["ok"] == true {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}
