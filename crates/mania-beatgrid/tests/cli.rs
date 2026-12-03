use std::process::Command;

#[test]
fn verify_cli_compares_the_optimizer_with_the_oracle() {
    let output = Command::new(env!("CARGO_BIN_EXE_beatgrid"))
        .args([
            "verify",
            "--seed",
            "29",
            "--cases",
            "5",
            "--oracle",
            "exhaustive",
            "--max-notes",
            "10",
        ])
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(report["passed"], true);
    assert_eq!(report["cases"], 5);
}
