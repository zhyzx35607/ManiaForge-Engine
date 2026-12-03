use serde_json::Value;
use std::{path::PathBuf, process::Command};

fn fixture(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("fixtures")
        .join(name)
}

fn run(args: &[&str]) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_mania-performance-rating"))
        .args(args)
        .output()
        .expect("run scoring CLI")
}

#[test]
fn scores_synthetic_fixture_with_repeatable_json_and_sweeps_accuracy() {
    let path = fixture("synthetic.json");
    let path = path.to_str().unwrap();
    let first = run(&["score", path]);
    let second = run(&["score", path]);
    assert!(first.status.success());
    assert_eq!(first.stdout, second.stdout);
    let shortcut = run(&["--synthetic"]);
    assert!(shortcut.status.success());
    assert_eq!(first.stdout, shortcut.stdout);

    let report: Value = serde_json::from_slice(&first.stdout).unwrap();
    assert_eq!(report["profile_version"], 3);
    assert_eq!(report["rounding"]["mode"], "nearest_ties_away_from_zero");
    assert_eq!(report["rounding"]["scope"], "derived_values");
    assert!(report["aggregation"]["total"].as_f64().unwrap() > 0.0);

    let sweep = run(&[
        "sweep",
        path,
        "--parameter",
        "accuracy",
        "--start",
        "0",
        "--end",
        "1",
        "--step",
        "0.5",
    ]);
    assert!(sweep.status.success());
    let rows: Value = serde_json::from_slice(&sweep.stdout).unwrap();
    assert_eq!(rows.as_array().unwrap().len(), 3);
    assert_eq!(rows[0]["report"]["accuracy"]["fraction"], 0.0);
    assert_eq!(rows[2]["report"]["accuracy"]["fraction"], 1.0);
    assert!(rows[0]["report"]["accuracy"]["score_override"]
        .as_bool()
        .unwrap());
}

#[test]
fn boundary_and_impossible_score_fixtures_are_checked() {
    for (name, expected) in [("boundary-perfect.json", 1.0), ("boundary-miss.json", 0.0)] {
        let path = fixture(name);
        let output = run(&[path.to_str().unwrap()]);
        assert!(output.status.success());
        let report: Value = serde_json::from_slice(&output.stdout).unwrap();
        assert_eq!(report["accuracy"]["fraction"], expected);
    }

    let path = fixture("invalid-judgement-count.json");
    let output = run(&[path.to_str().unwrap()]);
    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("judgment_count_mismatch"));
}
