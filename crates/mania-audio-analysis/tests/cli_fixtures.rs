use serde_json::Value;
use std::{fs, process::Command};

fn run(args: &[&str]) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_mania-audio-analysis"))
        .args(args)
        .output()
        .unwrap()
}

#[test]
fn committed_click_and_silence_fixtures_have_deterministic_json() {
    let click = concat!(env!("CARGO_MANIFEST_DIR"), "/fixtures/click-120bpm.wav");
    let first = run(&["wav", click]);
    let second = run(&["wav", click]);
    assert!(
        first.status.success(),
        "{}",
        String::from_utf8_lossy(&first.stderr)
    );
    assert_eq!(first.stdout, second.stdout);
    let result: Value = serde_json::from_slice(&first.stdout).unwrap();
    assert!((result["bpm"].as_f64().unwrap() - 120.0).abs() <= 1.0);
    assert_eq!(result["input"]["source"], "wav");
    assert_eq!(result["input"]["channel_count"], 1);
    assert_eq!(result["input"]["frame_count"], 128_000);
    let onsets = result["onsets"].as_array().unwrap();
    assert!(onsets.len() >= 14);
    assert!((onsets[0].as_f64().unwrap() - 0.5).abs() <= 0.08);

    let silence = concat!(env!("CARGO_MANIFEST_DIR"), "/fixtures/silence.wav");
    let output = run(&["wav", silence]);
    assert!(output.status.success());
    let result: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(result["bpm"], 0.0);
    assert_eq!(result["confidence"], 0.0);
    assert!(result["onsets"].as_array().unwrap().is_empty());
    assert!(result["diagnostic_warnings"]
        .as_array()
        .unwrap()
        .iter()
        .any(|warning| warning == "no_onsets_detected"));
}

#[test]
fn synthetic_cli_reports_tempo_at_supported_sample_rates() {
    for rate in [8_000, 16_000, 44_100, 48_000] {
        let rate_argument = rate.to_string();
        let output = run(&[
            "synthetic",
            "--kind",
            "click",
            "--bpm",
            "120",
            "--sample-rate",
            &rate_argument,
            "--seconds",
            "8",
        ]);
        assert!(
            output.status.success(),
            "{rate} Hz: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        let result: Value = serde_json::from_slice(&output.stdout).unwrap();
        assert!(
            (result["bpm"].as_f64().unwrap() - 120.0).abs() <= 1.0,
            "{rate} Hz estimated {} BPM",
            result["bpm"]
        );
        assert_eq!(result["sample_rate"], rate);
        assert_eq!(result["input"]["source"], "synthetic");
    }
}

#[test]
fn raw_cli_rejects_oversized_input_before_reading() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("fixtures/oversized.raw.tmp");
    let file = fs::File::create(&path).unwrap();
    file.set_len(400_000_004).unwrap();
    drop(file);
    let output = run(&[
        "raw-f32le",
        path.to_str().unwrap(),
        "--sample-rate",
        "16000",
    ]);
    fs::remove_file(path).unwrap();
    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("exceeds frame limit"));
}
