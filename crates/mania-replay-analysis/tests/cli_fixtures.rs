use serde_json::Value;
use std::{path::PathBuf, process::Command};

#[test]
fn cli_reports_exact_boundary_duplicate_miss_and_extra_results() {
    let fixtures = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("fixtures");
    let output = Command::new(env!("CARGO_BIN_EXE_mania-replay-analysis"))
        .arg("analyze")
        .arg(fixtures.join("boundaries-chart.json"))
        .arg(fixtures.join("boundaries-replay.json"))
        .output()
        .expect("run replay analyzer CLI");
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let report: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(report["schema_version"], 1);
    assert_eq!(report["total_objects"], 4);
    assert_eq!(report["counts"]["great"], 3);
    assert_eq!(report["counts"]["miss"], 1);
    assert_eq!(report["accuracy"], 0.75);
    assert_eq!(report["mean_signed_error_ms"], 23.0 / 3.0);
    assert_eq!(report["notes"][0]["error_ms"], 22);
    assert_eq!(report["notes"][0]["judgment"], "great");
    assert_eq!(report["notes"][1]["error_ms"], 0);
    assert_eq!(report["notes"][2]["judgment"], "miss");
    assert_eq!(report["notes"][3]["error_ms"], 1);
    assert_eq!(report["extra_presses"].as_array().unwrap().len(), 1);
    assert_eq!(report["extra_presses"][0]["time_ms"], 700);
}

#[test]
fn cli_accounts_for_hold_tail_and_missed_object() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let chart_path = root.join("fixtures/hold-check-chart.json");
    let replay_path = root.join("fixtures/hold-check-replay.json");
    std::fs::write(&chart_path, r#"{"keys":1,"objects":[{"time_ms":100,"column":0,"end_time_ms":200},{"time_ms":300,"column":0}]}"#).unwrap();
    std::fs::write(&replay_path, r#"{"keys":1,"events":[{"time_ms":100,"column":0,"action":"down"},{"time_ms":205,"column":0,"action":"up"}]}"#).unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_mania-replay-analysis"))
        .arg("analyze")
        .arg(&chart_path)
        .arg(&replay_path)
        .output()
        .expect("run replay analyzer CLI");
    let _ = std::fs::remove_file(chart_path);
    let _ = std::fs::remove_file(replay_path);
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let report: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(report["counts"]["great"], 1);
    assert_eq!(report["counts"]["miss"], 1);
    assert_eq!(report["notes"][0]["hold_completed"], true);
    assert_eq!(report["notes"][0]["hold_error_ms"], 5);
}

#[test]
fn generated_cli_cases_are_deterministic_and_malformed_input_is_localized() {
    let binary = env!("CARGO_BIN_EXE_mania-replay-analysis");
    for (mode, expected_great, expected_miss) in
        [("perfect", 8, 0), ("offset", 8, 0), ("miss", 0, 8)]
    {
        let run = || {
            Command::new(binary)
                .args(["analyze-fixture", mode, "8"])
                .output()
                .expect("run generated analyzer fixture")
        };
        let first = run();
        let second = run();
        assert!(first.status.success());
        assert_eq!(first.stdout, second.stdout, "{mode} output changed");
        let report: Value = serde_json::from_slice(&first.stdout).unwrap();
        assert_eq!(report["counts"]["great"], expected_great);
        assert_eq!(report["counts"]["miss"], expected_miss);
    }

    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let unique = format!("{}-{}", std::process::id(), "malformed");
    let chart_path = std::env::temp_dir().join(format!("mania-chart-{unique}.json"));
    let replay_path = std::env::temp_dir().join(format!("mania-replay-{unique}.json"));
    std::fs::copy(root.join("fixtures/chart.json"), &chart_path).unwrap();
    std::fs::write(&replay_path, r#"{"keys":4,"events":["bad"]}"#).unwrap();
    let output = Command::new(binary)
        .arg("analyze")
        .arg(&chart_path)
        .arg(&replay_path)
        .output()
        .expect("run malformed replay case");
    let _ = std::fs::remove_file(chart_path);
    let _ = std::fs::remove_file(replay_path);
    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("replay:"));
}
