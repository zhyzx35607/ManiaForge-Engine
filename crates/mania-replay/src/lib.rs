//! Deterministic replay analysis for ManiaForge charts.
//!
//! The public `MFR1` interchange format is UTF-8 text: `MFR1`, `keys=N`, then
//! one event per line as `time_ms,column,action` where action is `down` or
//! `up`. Times are absolute integer milliseconds, columns are zero-based, and
//! event order must be nondecreasing. Blank lines and `#` comments are allowed.
use mania_parser::{Chart, HitObject};
use serde::{Deserialize, Serialize};
use std::{fmt, str::FromStr};

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Action {
    Down,
    Up,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct ReplayEvent {
    pub time_ms: i64,
    pub column: u8,
    pub action: Action,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct Replay {
    pub keys: u8,
    pub events: Vec<ReplayEvent>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ReplayError {
    pub line: usize,
    pub message: String,
}
impl fmt::Display for ReplayError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "line {}: {}", self.line, self.message)
    }
}
impl std::error::Error for ReplayError {}

impl FromStr for Replay {
    type Err = ReplayError;
    fn from_str(input: &str) -> Result<Self, Self::Err> {
        parse(input)
    }
}

pub fn parse(input: &str) -> Result<Replay, ReplayError> {
    let fail = |line, message: &str| ReplayError {
        line,
        message: message.into(),
    };
    let mut lines = input
        .lines()
        .enumerate()
        .filter(|(_, l)| !l.trim().is_empty() && !l.trim().starts_with('#'));
    let (header_line, header) = lines.next().ok_or_else(|| fail(1, "missing MFR1 header"))?;
    if header.trim() != "MFR1" {
        return Err(fail(header_line + 1, "expected MFR1 header"));
    }
    let (keys_line, keys_text) = lines
        .next()
        .ok_or_else(|| fail(header_line + 2, "missing keys declaration"))?;
    let keys: u8 = keys_text
        .trim()
        .strip_prefix("keys=")
        .ok_or_else(|| fail(keys_line + 1, "expected keys=N"))?
        .parse()
        .map_err(|_| fail(keys_line + 1, "invalid key count"))?;
    if !(1..=18).contains(&keys) {
        return Err(fail(keys_line + 1, "key count must be between 1 and 18"));
    }
    let mut events = Vec::new();
    let mut prior: Option<ReplayEvent> = None;
    for (line_no, raw) in lines {
        let fields: Vec<_> = raw.trim().split(',').collect();
        if fields.len() != 3 {
            return Err(fail(line_no + 1, "event must be time_ms,column,down|up"));
        }
        let time_ms = fields[0]
            .parse::<i64>()
            .map_err(|_| fail(line_no + 1, "invalid timestamp"))?;
        let column = fields[1]
            .parse::<u8>()
            .map_err(|_| fail(line_no + 1, "invalid column"))?;
        if column >= keys {
            return Err(fail(line_no + 1, "column exceeds declared key count"));
        }
        let action = match fields[2] {
            "down" => Action::Down,
            "up" => Action::Up,
            _ => return Err(fail(line_no + 1, "action must be down or up")),
        };
        let event = ReplayEvent {
            time_ms,
            column,
            action,
        };
        if let Some(prev) = prior {
            if time_ms < prev.time_ms {
                return Err(fail(line_no + 1, "events must be time-ordered"));
            }
            if events.contains(&event) {
                return Err(fail(line_no + 1, "duplicate event"));
            }
        }
        prior = Some(event);
        events.push(event);
    }
    Ok(Replay { keys, events })
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq)]
pub struct HitWindows {
    pub great_ms: i64,
    pub good_ms: i64,
    pub ok_ms: i64,
}
impl Default for HitWindows {
    fn default() -> Self {
        Self {
            great_ms: 22,
            good_ms: 50,
            ok_ms: honderd(),
        }
    }
}
fn honderd() -> i64 {
    100
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Judgment {
    Great,
    Good,
    Ok,
    Miss,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct ObjectResult {
    pub object_index: usize,
    pub column: u8,
    pub time_ms: i64,
    pub judgment: Judgment,
    pub error_ms: Option<i64>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Analysis {
    pub total_objects: usize,
    pub counts: JudgmentCounts,
    /// Weighted score fraction: Great=1, Good=2/3, OK=1/3, Miss=0.
    pub accuracy: f64,
    /// Population standard deviation of matched signed errors, in milliseconds.
    pub unstable_rate_ms: f64,
    pub mean_signed_error_ms: Option<f64>,
    pub mean_absolute_error_ms: Option<f64>,
    pub objects: Vec<ObjectResult>,
}
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct JudgmentCounts {
    pub great: usize,
    pub good: usize,
    pub ok: usize,
    pub miss: usize,
}

pub fn analyze(chart: &Chart, replay: &Replay, windows: HitWindows) -> Result<Analysis, String> {
    if chart.keys != replay.keys {
        return Err("chart and replay key counts differ".into());
    }
    if windows.great_ms < 0 || windows.good_ms < windows.great_ms || windows.ok_ms < windows.good_ms
    {
        return Err("hit windows must be nonnegative and ordered".into());
    }
    let mut downs: Vec<Vec<i64>> = vec![Vec::new(); usize::from(replay.keys)];
    let mut held_since = vec![None; usize::from(replay.keys)];
    let mut releases = vec![Vec::new(); usize::from(replay.keys)];
    for e in &replay.events {
        let col = usize::from(e.column);
        match e.action {
            Action::Down => {
                if held_since[col].is_some() {
                    return Err(format!("key {} pressed twice without release", e.column));
                }
                held_since[col] = Some(e.time_ms);
                downs[col].push(e.time_ms);
            }
            Action::Up => {
                if held_since[col].take().is_none() {
                    return Err(format!("key {} released without press", e.column));
                }
                releases[col].push(e.time_ms);
            }
        }
    }
    let mut cursors = vec![0usize; usize::from(replay.keys)];
    let mut objects = Vec::with_capacity(chart.hit_objects.len());
    let mut errors = Vec::new();
    let mut counts = JudgmentCounts::default();
    for (i, object) in chart.hit_objects.iter().enumerate() {
        let c = usize::from(object.column);
        let candidates = &downs[c];
        let cursor = cursors[c];
        let candidate = candidates
            .iter()
            .enumerate()
            .skip(cursor)
            .filter(|(_, t)| t.abs_diff(object.time) <= windows.ok_ms as u64)
            .min_by_key(|(_, t)| (t.abs_diff(object.time), **t));
        let (judgment, error) = if let Some((idx, time)) = candidate {
            if object.is_hold
                && !releases[c]
                    .iter()
                    .any(|release| *release >= object.end_time && *release >= *time)
            {
                return Err(format!(
                    "hold object {i} has no release at or after its tail"
                ));
            }
            cursors[c] = idx + 1;
            let error = time.saturating_sub(object.time);
            errors.push(error as f64);
            let magnitude = error.unsigned_abs();
            let judgment = if magnitude <= windows.great_ms as u64 {
                Judgment::Great
            } else if magnitude <= windows.good_ms as u64 {
                Judgment::Good
            } else {
                Judgment::Ok
            };
            (judgment, Some(error))
        } else {
            (Judgment::Miss, None)
        };
        match judgment {
            Judgment::Great => counts.great += 1,
            Judgment::Good => counts.good += 1,
            Judgment::Ok => counts.ok += 1,
            Judgment::Miss => counts.miss += 1,
        }
        objects.push(ObjectResult {
            object_index: i,
            column: object.column,
            time_ms: object.time,
            judgment,
            error_ms: error,
        });
    }
    let n = objects.len();
    let score = counts.great as f64 + counts.good as f64 * (2.0 / 3.0) + counts.ok as f64 / 3.0;
    let mean = (!errors.is_empty()).then(|| errors.iter().sum::<f64>() / errors.len() as f64);
    let mean_abs = (!errors.is_empty())
        .then(|| errors.iter().map(|e| e.abs()).sum::<f64>() / errors.len() as f64);
    let ur = mean.map_or(0.0, |m| {
        (errors.iter().map(|e| (e - m).powi(2)).sum::<f64>() / errors.len() as f64).sqrt()
    });
    Ok(Analysis {
        total_objects: n,
        counts,
        accuracy: if n == 0 { 1.0 } else { score / n as f64 },
        unstable_rate_ms: ur,
        mean_signed_error_ms: mean,
        mean_absolute_error_ms: mean_abs,
        objects,
    })
}

/// Holds are judged by their head press; a hold's duration/tail is not analyzed.
#[allow(dead_code)]
fn _object_is_hold(object: &HitObject) -> bool {
    object.is_hold
}

#[cfg(test)]
mod tests {
    use super::*;
    const FIXTURE: &str = include_str!("../fixtures/synthetic.mfr");
    #[test]
    fn synthetic_chords_holds_misses_and_metrics_are_stable() {
        let replay: Replay = FIXTURE.parse().unwrap();
        let chart = mania_parser::parse("[General]\nMode:3\n[Difficulty]\nCircleSize:2\n[HitObjects]\n64,192,100,1,0\n192,192,100,1,0\n64,192,300,128,0,500:0:0:0:0:\n192,192,500,1,0\n64,192,700,1,0").unwrap();
        let result = analyze(&chart, &replay, HitWindows::default()).unwrap();
        assert_eq!(
            result.counts,
            JudgmentCounts {
                great: 2,
                good: 0,
                ok: 0,
                miss: 3
            }
        );
        assert_eq!(result.mean_signed_error_ms, Some(10.0));
        assert_eq!(result.mean_absolute_error_ms, Some(10.0));
        assert_eq!(result.unstable_rate_ms, 0.0);
        assert_eq!(result.accuracy, 2.0 / 5.0);
        assert_eq!(serde_json::to_value(result).unwrap()["total_objects"], 5);
    }
    #[test]
    fn parser_rejects_bad_order_duplicates_and_columns() {
        assert!("MFR1\nkeys=2\n10,0,down\n9,1,down"
            .parse::<Replay>()
            .is_err());
        assert!("MFR1\nkeys=2\n10,0,down\n10,0,down"
            .parse::<Replay>()
            .is_err());
        assert!("MFR1\nkeys=2\n10,2,down".parse::<Replay>().is_err());
    }
}
