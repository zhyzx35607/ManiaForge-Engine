use serde_json::Value;
use std::process::{Command, Output};

fn run(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_mania-chart-generator"))
        .args(args)
        .output()
        .expect("run mania-chart-generator")
}

#[test]
fn generate_flags_return_chart_and_constraint_report() {
    let output = run(&[
        "generate",
        "--seed",
        "8128",
        "--key-count",
        "4",
        "--bpm",
        "120",
        "--duration-beats",
        "4",
        "--density-min",
        "1",
        "--density-max",
        "2",
    ]);

    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let result: Value = serde_json::from_slice(&output.stdout).expect("JSON result");
    assert_eq!(result["summary"]["seed"], 8128);
    assert_eq!(result["summary"]["event_count"], 8);
    assert_eq!(result["report"]["realized_density"], 2.0);
    assert!(String::from_utf8_lossy(&output.stderr).contains("constraints=ok"));
}

#[test]
fn infeasible_constraints_return_an_actionable_json_diagnostic() {
    let output = run(&[
        "generate",
        "--seed",
        "7",
        "--key-count",
        "1",
        "--bpm",
        "120",
        "--duration-beats",
        "1",
        "--subdivisions-per-beat",
        "2",
        "--density-min",
        "2",
        "--density-max",
        "2",
        "--minimum-lane-spacing-ms",
        "500",
    ]);

    assert_eq!(output.status.code(), Some(2));
    let diagnostic: Value = serde_json::from_slice(&output.stdout).expect("JSON diagnostic");
    assert_eq!(diagnostic["diagnostic"]["kind"], "infeasible");
    assert!(diagnostic["diagnostic"]["message"]
        .as_str()
        .expect("diagnostic message")
        .contains("relax lane spacing"));
}
