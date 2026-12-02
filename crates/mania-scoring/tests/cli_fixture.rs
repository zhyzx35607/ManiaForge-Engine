use std::{path::PathBuf, process::Command};

#[test]
fn scenario_cli_matches_golden_json() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let output = Command::new(env!("CARGO_BIN_EXE_mania-scoring"))
        .args(["evaluate", "fixtures/scenario.json"])
        .current_dir(&root)
        .output()
        .expect("run scoring CLI");
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let actual: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    let expected: serde_json::Value =
        serde_json::from_slice(&std::fs::read(root.join("fixtures/scenario.golden.json")).unwrap())
            .unwrap();
    assert_eq!(actual, expected);
}
