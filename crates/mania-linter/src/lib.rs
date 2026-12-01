use mania_parser::Chart;
use serde::Serialize;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Severity {
    Warning,
    Error,
}
#[derive(Clone, Debug, Serialize)]
pub struct Diagnostic {
    pub code: String,
    pub severity: Severity,
    pub time: Option<i64>,
    pub message: String,
    pub suggestion: String,
}

/// Checks timing-grid alignment, hold conflicts, bursts, chord density, BPM and SV values.
pub fn lint(chart: &Chart) -> Vec<Diagnostic> {
    let mut out = Vec::new();
    for (i, point) in chart.timing_points.iter().enumerate() {
        if let Some(bpm) = point.bpm() {
            if !(30.0..=400.0).contains(&bpm) {
                out.push(diag(
                    "bpm-anomaly",
                    Severity::Warning,
                    point.time as i64,
                    format!("BPM {bpm:.1} is outside 30–400"),
                    "Verify the timing point and inherited status.",
                ));
            }
        }
        if let Some(sv) = point.sv() {
            if !(0.1..=10.0).contains(&sv) {
                out.push(diag(
                    "sv-anomaly",
                    Severity::Warning,
                    point.time as i64,
                    format!("SV multiplier {sv:.2} is outside 0.1–10"),
                    "Verify the inherited beat length.",
                ));
            }
        }
        if i > 0 && point.time == chart.timing_points[i - 1].time {
            out.push(diag(
                "timing-collision",
                Severity::Warning,
                point.time as i64,
                "Multiple timing points share a timestamp".into(),
                "Check timing-point precedence.",
            ));
        }
    }
    let mut previous: Vec<Option<i64>> = vec![None; usize::from(chart.keys.max(1))];
    let mut holds: Vec<Option<i64>> = vec![None; previous.len()];
    let mut index = 0;
    while index < chart.hit_objects.len() {
        let time = chart.hit_objects[index].time;
        let mut end = index + 1;
        while end < chart.hit_objects.len() && chart.hit_objects[end].time == time {
            end += 1;
        }
        let group = &chart.hit_objects[index..end];
        let mut columns = vec![0usize; previous.len()];
        for object in group {
            let column = usize::from(object.column).min(columns.len() - 1);
            columns[column] += 1;
            if holds[column].is_some_and(|tail| time < tail) {
                out.push(diag(
                    "ln-overlap",
                    Severity::Error,
                    time,
                    format!("Note overlaps an active hold in column {}", column + 1),
                    "Move the note or shorten the hold.",
                ));
            }
            if let Some(last) = previous[column] {
                let gap = time - last;
                if gap > 0 && gap < 35 {
                    out.push(diag(
                        "column-spam",
                        Severity::Warning,
                        time,
                        format!("Column {} repeats after {gap} ms", column + 1),
                        "Check whether this interval is intentional and playable.",
                    ));
                }
            }
            if object.is_hold {
                holds[column] = Some(object.end_time);
            }
            previous[column] = Some(time);
            if let Some(point) = chart
                .timing_points
                .iter()
                .rev()
                .find(|p| p.uninherited && p.time <= time as f64)
            {
                let beat = point.beat_length;
                if beat > 0.0 {
                    let phase = (time as f64 / beat).rem_euclid(0.25);
                    let distance = phase.min(0.25 - phase) * beat;
                    if distance > 18.0 {
                        out.push(diag(
                            "unsnapped-note",
                            Severity::Warning,
                            time,
                            format!("Note is {distance:.0} ms off a quarter-beat subdivision"),
                            "Check the intended rhythmic subdivision.",
                        ));
                    }
                }
            }
        }
        let occupied = columns.iter().filter(|&&count| count > 0).count();
        if group.len() >= 5 && occupied >= 4 {
            out.push(diag(
                "chord-density",
                Severity::Warning,
                time,
                format!("{}-note chord spans {occupied} columns", group.len()),
                "Review whether the simultaneous input is playable.",
            ));
        }
        index = end;
    }
    out
}
fn diag(
    code: &str,
    severity: Severity,
    time: i64,
    message: String,
    suggestion: &str,
) -> Diagnostic {
    Diagnostic {
        code: code.into(),
        severity,
        time: Some(time),
        message,
        suggestion: suggestion.into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn catches_overlaps_bursts_and_timing_anomalies() {
        let chart = mania_parser::parse("osu file format v14\n[General]\nMode:3\n[Difficulty]\nCircleSize:4\n[TimingPoints]\n0,10,4,2,0,100,1,0\n100,-5,4,2,0,100,0,0\n[HitObjects]\n64,192,0,128,0,500:0:0:0:0:\n64,192,100,1,0\n64,192,120,1,0").unwrap();
        let diagnostics = lint(&chart);
        assert!(diagnostics.iter().any(|d| d.code == "ln-overlap"));
        assert!(diagnostics.iter().any(|d| d.code == "bpm-anomaly"));
        assert!(diagnostics.iter().any(|d| d.code == "sv-anomaly"));
        assert!(diagnostics.iter().any(|d| d.code == "column-spam"));
    }
}
