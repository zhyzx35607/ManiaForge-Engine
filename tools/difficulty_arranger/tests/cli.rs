use mania_chart_converter::{import, Format};
use std::{fs, path::PathBuf, process::Command};

struct OutputFile(PathBuf);

impl Drop for OutputFile {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

#[test]
fn cli_exports_a_lighter_difficulty_without_changing_source_audio_or_timing() {
    let fixture_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("fixtures");
    let input_path = fixture_dir.join("phrase-chart.osu");
    let output_path = fixture_dir.join(format!(".smoke-{}.osu", std::process::id()));
    let output_guard = OutputFile(output_path.clone());
    let input_before = fs::read(&input_path).expect("fixture chart should be readable");

    let status = Command::new(env!("CARGO_BIN_EXE_difficulty-arranger"))
        .arg(&input_path)
        .args(["--preset", "easy", "--output"])
        .arg(&output_path)
        .status()
        .expect("arranger CLI should start");
    assert!(status.success());

    let source = fs::read_to_string(&input_path).expect("source chart should still be readable");
    let output = fs::read_to_string(&output_path).expect("CLI should write an osu chart");
    assert_eq!(input_before, fs::read(&input_path).unwrap());
    assert_eq!(
        section(&source, "TimingPoints"),
        section(&output, "TimingPoints")
    );
    assert_eq!(
        field(&source, "AudioFilename"),
        field(&output, "AudioFilename")
    );
    assert!(output.contains("Version:Original 4K (Easy)"));
    assert!(output.lines().any(|line| line == "64,192,0,5,2,2:1:0:80:"));
    assert!(fixture_dir.join("phrase-tone.wav").is_file());

    let original = import(&source, Format::Osu).unwrap().chart;
    let easier = import(&output, Format::Osu).unwrap().chart;
    assert_eq!(original.keys, 4);
    assert_eq!(easier.keys, 4);
    assert_eq!(original.timing_points, easier.timing_points);
    assert!(easier.hit_objects.len() < original.hit_objects.len());
    for phrase_start in [0, 8_000, 16_000, 25_600] {
        let first_source_onset = original
            .hit_objects
            .iter()
            .filter(|object| object.time >= phrase_start)
            .map(|object| object.time)
            .min()
            .expect("fixture has a note in each phrase");
        assert!(easier
            .hit_objects
            .iter()
            .any(|object| object.time == first_source_onset));
    }
    for hold in easier.hit_objects.iter().filter(|object| object.is_hold) {
        assert!(original.hit_objects.iter().any(|source_hold| {
            source_hold.is_hold
                && source_hold.column == hold.column
                && source_hold.time == hold.time
                && source_hold.end_time == hold.end_time
        }));
    }

    drop(output_guard);
}

#[test]
fn cli_refuses_a_hard_link_to_the_source_as_output() {
    let fixture_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("fixtures");
    let input_path = fixture_dir.join("phrase-chart.osu");
    let output_path = fixture_dir.join(format!(".hard-link-{}.osu", std::process::id()));
    let output_guard = OutputFile(output_path.clone());
    let input_before = fs::read(&input_path).expect("fixture chart should be readable");
    fs::hard_link(&input_path, &output_path).expect("fixture filesystem should support hard links");

    let status = Command::new(env!("CARGO_BIN_EXE_difficulty-arranger"))
        .arg(&input_path)
        .args(["--preset", "easy", "--output"])
        .arg(&output_path)
        .status()
        .expect("arranger CLI should start");

    assert!(!status.success());
    assert_eq!(input_before, fs::read(&input_path).unwrap());
    drop(output_guard);
}

fn section<'a>(source: &'a str, wanted: &str) -> Vec<&'a str> {
    let mut current = "";
    let mut lines = Vec::new();
    for line in source.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with('[') && trimmed.ends_with(']') {
            current = &trimmed[1..trimmed.len() - 1];
        } else if current == wanted {
            lines.push(line);
        }
    }
    lines
}

fn field<'a>(source: &'a str, key: &str) -> Option<&'a str> {
    source.lines().find_map(|line| {
        let (field, value) = line.split_once(':')?;
        (field.trim() == key).then_some(value.trim())
    })
}
