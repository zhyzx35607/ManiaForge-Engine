//! Bounded deterministic replay parsing and chart analysis.
//!
//! Accuracy is the weighted fraction Great=1, Good=2/3, OK=1/3, Miss=0.
//! Timing deviation is the population standard deviation of matched hit offsets.
//! `unstable_rate_ms` reports that deviation once the configured minimum sample
//! count is met, so its formula and sample threshold are explicit in the report.
pub use mania_replay::*;

use std::fmt;

pub const MAX_JSON_BYTES: usize = 16 * 1024 * 1024;

#[derive(Debug)]
pub struct BoundedParseError(pub String);

impl fmt::Display for BoundedParseError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

impl std::error::Error for BoundedParseError {}

/// Parse a replay JSON document with byte, event-count, lane, and state limits.
pub fn parse_replay_json(input: &[u8]) -> Result<Replay, BoundedParseError> {
    if input.len() > MAX_JSON_BYTES {
        return Err(BoundedParseError(format!(
            "input exceeds {MAX_JSON_BYTES} byte limit"
        )));
    }
    let replay: Replay = serde_json::from_slice(input)
        .map_err(|error| BoundedParseError(format!("malformed replay JSON: {error}")))?;
    if replay.events.len() > MAX_REPLAY_EVENTS {
        return Err(BoundedParseError(format!(
            "replay exceeds {MAX_REPLAY_EVENTS} event limit"
        )));
    }
    replay.validate().map_err(BoundedParseError)?;
    Ok(replay)
}

/// Parse chart JSON with bounded bytes and object count.
pub fn parse_chart_json(input: &[u8]) -> Result<JsonChart, BoundedParseError> {
    if input.len() > MAX_JSON_BYTES {
        return Err(BoundedParseError(format!(
            "input exceeds {MAX_JSON_BYTES} byte limit"
        )));
    }
    let chart: JsonChart = serde_json::from_slice(input)
        .map_err(|error| BoundedParseError(format!("malformed chart JSON: {error}")))?;
    if chart.objects.len() > MAX_REPLAY_EVENTS {
        return Err(BoundedParseError(format!(
            "chart exceeds {MAX_REPLAY_EVENTS} object limit"
        )));
    }
    Ok(chart)
}

/// Parse bounded MFR1 text using the canonical replay interchange parser.
pub fn parse_mfr1(input: &str) -> Result<Replay, BoundedParseError> {
    if input.len() > MAX_JSON_BYTES {
        return Err(BoundedParseError(format!(
            "input exceeds {MAX_JSON_BYTES} byte limit"
        )));
    }
    mania_replay::parse(input).map_err(|error| BoundedParseError(error.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use mania_parser::{Chart, HitObject};

    #[test]
    fn simultaneous_notes_align_and_extra_presses_are_diagnosed() {
        let chart = Chart {
            keys: 2,
            hit_objects: (0..2)
                .map(|column| HitObject {
                    time: 100,
                    end_time: 100,
                    column,
                    is_hold: false,
                })
                .collect(),
            ..Chart::default()
        };
        let replay = Replay {
            keys: 2,
            events: vec![
                ReplayEvent {
                    time_ms: 100,
                    column: 0,
                    action: Action::Down,
                },
                ReplayEvent {
                    time_ms: 100,
                    column: 0,
                    action: Action::Up,
                },
                ReplayEvent {
                    time_ms: 100,
                    column: 1,
                    action: Action::Down,
                },
                ReplayEvent {
                    time_ms: 100,
                    column: 1,
                    action: Action::Up,
                },
                ReplayEvent {
                    time_ms: 500,
                    column: 0,
                    action: Action::Down,
                },
                ReplayEvent {
                    time_ms: 500,
                    column: 0,
                    action: Action::Up,
                },
            ],
        };
        let report = analyze_with_config(&chart, &replay, AnalysisConfig::default()).unwrap();
        assert_eq!(report.counts.great, 2);
        assert_eq!(
            report
                .diagnostics
                .iter()
                .map(|d| d.code.as_str())
                .collect::<Vec<_>>(),
            ["unmatched_press", "unmatched_release"]
        );
    }

    #[test]
    fn parser_rejects_input_over_byte_limit() {
        let oversized = vec![b' '; MAX_JSON_BYTES + 1];
        assert!(parse_replay_json(&oversized)
            .unwrap_err()
            .to_string()
            .contains("byte limit"));
    }
}
