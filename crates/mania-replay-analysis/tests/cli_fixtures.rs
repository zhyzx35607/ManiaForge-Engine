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
    assert_eq!(report["objects"][0]["error_ms"], 22);
    assert_eq!(report["objects"][0]["judgment"], "great");
    assert_eq!(report["objects"][1]["error_ms"], 0);
    assert_eq!(report["objects"][2]["judgment"], "miss");
    assert_eq!(report["objects"][3]["error_ms"], 1);
    assert_eq!(report["diagnostics"].as_array().unwrap().len(), 1);
    assert_eq!(report["diagnostics"][0]["code"], "unmatched_press");
}
