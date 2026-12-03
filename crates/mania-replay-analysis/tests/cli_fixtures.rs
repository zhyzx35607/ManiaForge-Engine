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
fn cli_accepts_the_mfr1_replay_representation_deterministically() {
    let fixtures = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("fixtures");
    let run = || {
        Command::new(env!("CARGO_BIN_EXE_mania-replay-analysis"))
            .arg("analyze")
            .arg(fixtures.join("chart.json"))
            .arg(fixtures.join("replay.mfr"))
            .output()
            .expect("run MFR1 replay analyzer CLI")
    };
    let output = run();
    let repeated_output = run();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(output.stdout, repeated_output.stdout);
    let report: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(report["schema_version"], 1);
    assert_eq!(report["counts"]["great"], 3);
    assert_eq!(report["extra_presses"].as_array().unwrap().len(), 1);
}

#[test]
fn cli_reports_hold_tail_outcomes_deterministically() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let binary = env!("CARGO_BIN_EXE_mania-replay-analysis");
    let chart_path = root.join("fixtures/hold-check-chart.json");
    let replay_path = root.join("fixtures/hold-check-replay.json");
    let run = || {
        Command::new(binary)
            .arg("analyze")
            .arg(&chart_path)
            .arg(&replay_path)
            .output()
            .expect("run replay analyzer CLI")
    };
    let output = run();
    let repeated_output = run();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(output.stdout, repeated_output.stdout);
    let report: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(report["counts"]["great"], 2);
    assert_eq!(report["counts"]["miss"], 0);
    assert_eq!(report["notes"][0]["hold_completed"], true);
    assert_eq!(report["notes"][0]["hold_error_ms"], 5);
    assert_eq!(report["notes"][1]["hold_completed"], false);
    assert_eq!(report["notes"][1]["hold_error_ms"], -50);
    assert_eq!(report["timing_excluded_hold_tail_count"], 2);
}

#[test]
fn cli_applies_versioned_judgment_windows_and_histogram_width() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("fixtures");
    let binary = env!("CARGO_BIN_EXE_mania-replay-analysis");
    let run = || {
        Command::new(binary)
            .arg("analyze")
            .arg(root.join("config-chart.json"))
            .arg(root.join("config-replay.json"))
            .arg(root.join("config.json"))
            .output()
            .expect("run analyzer with custom config")
    };
    let output = run();
    let repeated_output = run();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(output.stdout, repeated_output.stdout);
    let report: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(report["counts"]["good"], 1);
    assert_eq!(report["accuracy"], 2.0 / 3.0);
    assert_eq!(report["hit_error_histogram"][0]["lower_ms"], 5);
    assert_eq!(report["hit_error_histogram"][0]["upper_ms"], 10);
}

#[test]
fn generated_cli_cases_are_deterministic_and_malformed_input_is_localized() {
    let binary = env!("CARGO_BIN_EXE_mania-replay-analysis");
    for (mode, expected_great, expected_miss) in [
        ("perfect", 8, 0),
        ("offset", 8, 0),
        ("miss", 0, 8),
        ("simultaneous", 8, 0),
        ("duplicate-press", 8, 0),
    ] {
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
        if mode == "duplicate-press" {
            assert_eq!(report["extra_presses"].as_array().unwrap().len(), 1);
            assert_eq!(report["extra_presses"][0]["duplicate"], true);
        }
    }

    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let chart_path = root.join("fixtures/chart.json");
    let replay_path = root.join("fixtures/malformed-replay.json");
    let run = || {
        Command::new(binary)
            .arg("analyze")
            .arg(&chart_path)
            .arg(&replay_path)
            .output()
            .expect("run malformed replay case")
    };
    let output = run();
    let repeated_output = run();
    assert!(!output.status.success());
    assert_eq!(output.stderr, repeated_output.stderr);
    assert!(output.stdout.is_empty());
    let diagnostic: Value = serde_json::from_slice(&output.stderr).unwrap();
    assert_eq!(diagnostic["schema_version"], 1);
    assert_eq!(diagnostic["source"], "replay");
    assert!(diagnostic["message"].as_str().unwrap().contains("replay:"));
}
