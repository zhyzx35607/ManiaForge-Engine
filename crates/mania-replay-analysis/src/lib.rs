//! Bounded deterministic replay parsing and chart analysis.
pub use mania_replay::*;

use std::fmt;

pub const MAX_JSON_BYTES: usize = 16 * 1024 * 1024;

/// Convert a microsecond timestamp to the analyzer's millisecond time base.
/// Conversion truncates toward zero and rejects values outside the `i64` range.
pub fn micros_to_millis(micros: i128) -> Result<i64, BoundedParseError> {
    i64::try_from(micros / 1_000)
        .map_err(|_| BoundedParseError("timestamp is outside the millisecond range".into()))
}

#[derive(Debug)]
pub struct BoundedParseError(pub String);

impl fmt::Display for BoundedParseError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

impl std::error::Error for BoundedParseError {}

/// Parse replay JSON after enforcing byte, event-count, and structural limits.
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

/// Parse a chart document, with bounded JSON size and object-count checks.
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
    if !(1..=18).contains(&chart.keys) {
        return Err(BoundedParseError(
            "key count must be between 1 and 18".into(),
        ));
    }
    if chart.objects.iter().any(|object| {
        object.column >= chart.keys || object.end_time_ms.is_some_and(|end| end < object.time_ms)
    }) {
        return Err(BoundedParseError(
            "chart contains invalid lane or hold timing".into(),
        ));
    }
    if chart
        .objects
        .windows(2)
        .any(|pair| pair[0].time_ms > pair[1].time_ms)
    {
        return Err(BoundedParseError(
            "chart objects must be time-ordered".into(),
        ));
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
    fn parser_enforces_event_cap_and_simultaneous_alignment_attributes_extras() {
        let too_many = format!(
            "{{\"keys\":1,\"events\":[{}]}}",
            (0..=MAX_REPLAY_EVENTS)
                .map(|_| "{\"time_ms\":0,\"column\":0,\"action\":\"down\"}")
                .collect::<Vec<_>>()
                .join(",")
        );
        assert!(parse_replay_json(too_many.as_bytes()).is_err());

        let chart = Chart {
            keys: 2,
            hit_objects: vec![
                HitObject {
                    time: 100,
                    end_time: 100,
                    column: 0,
                    is_hold: false,
                },
                HitObject {
                    time: 100,
                    end_time: 100,
                    column: 1,
                    is_hold: false,
                },
            ],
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
        let analysis = analyze_with_config(&chart, &replay, AnalysisConfig::default()).unwrap();
        assert_eq!(analysis.counts.great, 2);
        assert_eq!(analysis.diagnostics.len(), 1);
        assert_eq!(analysis.diagnostics[0].code, "unmatched_press");
        assert!(parse_mfr1("MFR1\nkeys=1\n1,0,down\n1,0,up\n").is_ok());
        assert!(parse_replay_json(br#"{"keys":1,"events":[{"time_ms":1,"column":0,"action":"down"},{"time_ms":1,"column":0,"action":"down"}]}"#).is_err());
        assert!(parse_mfr1("MFR1\nkeys=1\n2,0,down\n1,0,up\n").is_err());
    }

    #[test]
    fn hold_uses_its_own_release_and_each_press_is_consumed_once() {
        let chart = Chart {
            keys: 1,
            hit_objects: vec![
                HitObject {
                    time: 100,
                    end_time: 300,
                    column: 0,
                    is_hold: true,
                },
                HitObject {
                    time: 400,
                    end_time: 400,
                    column: 0,
                    is_hold: false,
                },
            ],
            ..Chart::default()
        };
        let replay = Replay {
            keys: 1,
            events: vec![
                ReplayEvent {
                    time_ms: 100,
                    column: 0,
                    action: Action::Down,
                },
                ReplayEvent {
                    time_ms: 200,
                    column: 0,
                    action: Action::Up,
                },
                ReplayEvent {
                    time_ms: 400,
                    column: 0,
                    action: Action::Down,
                },
                ReplayEvent {
                    time_ms: 400,
                    column: 0,
                    action: Action::Up,
                },
            ],
        };
        let report = analyze_with_config(&chart, &replay, AnalysisConfig::default()).unwrap();
        assert_eq!(report.objects[0].hold_completed, Some(false));
        assert_eq!(report.objects[1].judgment, Judgment::Great);
        assert_eq!(report.diagnostics.len(), 0);
    }

    #[test]
    fn checked_time_conversion_rejects_unrepresentable_milliseconds() {
        assert_eq!(micros_to_millis(1_999).unwrap(), 1);
        assert_eq!(micros_to_millis(-1_999).unwrap(), -1);
        assert!(micros_to_millis(i128::MAX).is_err());
        assert!(micros_to_millis(i128::MIN).is_err());
    }

    #[test]
    fn overlapping_windows_are_resolved_in_chart_order_and_reported() {
        let chart = Chart {
            keys: 1,
            hit_objects: vec![
                HitObject {
                    time: 100,
                    end_time: 100,
                    column: 0,
                    is_hold: false,
                },
                HitObject {
                    time: 130,
                    end_time: 130,
                    column: 0,
                    is_hold: false,
                },
            ],
            ..Chart::default()
        };
        let replay = Replay {
            keys: 1,
            events: vec![
                ReplayEvent {
                    time_ms: 115,
                    column: 0,
                    action: Action::Down,
                },
                ReplayEvent {
                    time_ms: 115,
                    column: 0,
                    action: Action::Up,
                },
            ],
        };
        let report = analyze(&chart, &replay, HitWindows::default()).unwrap();
        assert_eq!(report.objects[0].error_ms, Some(15));
        assert_eq!(report.objects[1].judgment, Judgment::Miss);
        assert_eq!(report.diagnostics[0].code, "ambiguous_match");
    }
}
