use mania_pp::{CalculationInput, EngineInput};
use std::{env, fs, process::ExitCode};

fn main() -> ExitCode {
    let args: Vec<_> = env::args().collect();
    if args.len() != 3 || !["calculate", "engine"].contains(&args[1].as_str()) {
        eprintln!("usage: mania-pp <calculate|engine> INPUT.json");
        return ExitCode::FAILURE;
    }
    let output = match fs::read(&args[2]) {
        Ok(bytes) if args[1] == "engine" => match serde_json::from_slice::<EngineInput>(&bytes) {
            Ok(input) => match input.calculate() {
                Ok(result) => serde_json::json!({"ok": true, "result": result}),
                Err(error) => serde_json::json!({"ok": false, "diagnostics": error.0}),
            },
            Err(error) => {
                serde_json::json!({"ok": false, "diagnostics": [{"code":"invalid_json", "message":error.to_string()}]})
            }
        },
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
