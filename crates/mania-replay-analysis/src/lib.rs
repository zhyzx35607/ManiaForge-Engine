//! Bounded deterministic replay parsing and chart analysis.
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

/// Parse replay events independently so callers can report every invalid row
/// while retaining the valid, time-ordered prefix. Diagnostics use input row
/// indexes and the returned replay is safe to pass to the analyzer.
pub fn parse_replay_json_diagnostic(
    input: &[u8],
) -> Result<(Replay, Vec<String>), BoundedParseError> {
    if input.len() > MAX_JSON_BYTES {
        return Err(BoundedParseError(format!(
            "input exceeds {MAX_JSON_BYTES} byte limit"
        )));
    }
    #[derive(serde::Deserialize)]
    struct RawReplay {
        keys: u8,
        events: Vec<serde_json::Value>,
    }
    let raw: RawReplay = serde_json::from_slice(input)
        .map_err(|error| BoundedParseError(format!("malformed replay JSON: {error}")))?;
    if raw.events.len() > MAX_REPLAY_EVENTS {
        return Err(BoundedParseError(format!(
            "replay exceeds {MAX_REPLAY_EVENTS} event limit"
        )));
    }
    if !(1..=18).contains(&raw.keys) {
        return Err(BoundedParseError(
            "key count must be between 1 and 18".into(),
        ));
    }
    let mut replay = Replay {
        keys: raw.keys,
        events: Vec::new(),
    };
    let mut diagnostics = Vec::new();
    let mut held = vec![false; usize::from(raw.keys)];
    for (index, value) in raw.events.into_iter().enumerate() {
        let event: ReplayEvent = match serde_json::from_value(value) {
            Ok(event) => event,
            Err(error) => {
                diagnostics.push(format!("event {index}: malformed event: {error}"));
                continue;
            }
        };
        if event.column >= raw.keys {
            diagnostics.push(format!(
                "event {index}: lane {} exceeds key count",
                event.column
            ));
            continue;
        }
        if replay
            .events
            .last()
            .is_some_and(|prior| prior.time_ms > event.time_ms)
        {
            diagnostics.push(format!("event {index}: timestamp is out of order"));
            continue;
        }
        let state = &mut held[usize::from(event.column)];
        match event.action {
            Action::Down if *state => {
                diagnostics.push(format!("event {index}: duplicate key-down"));
                continue;
            }
            Action::Up if !*state => {
                diagnostics.push(format!("event {index}: key-up without key-down"));
                continue;
            }
            Action::Down => *state = true,
            Action::Up => *state = false,
        }
        if replay.events.last().is_some_and(|prior| {
            prior.time_ms == event.time_ms
                && prior.column == event.column
                && prior.action == event.action
        }) {
            diagnostics.push(format!("event {index}: duplicate event"));
            continue;
        }
        replay.events.push(event);
    }
    Ok((replay, diagnostics))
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
    fn diagnostic_parser_keeps_valid_prefix_and_matching_ties_choose_earlier_press() {
        let input = br#"{"keys":1,"events":[{"time_ms":90,"column":0,"action":"down"},{"time_ms":90,"column":0,"action":"up"},{"time_ms":120,"column":0,"action":"down"},{"time_ms":110,"column":0,"action":"up"}]}"#;
        let (replay, diagnostics) = parse_replay_json_diagnostic(input).unwrap();
        assert_eq!(replay.events.len(), 3);
        assert_eq!(diagnostics.len(), 1);
        assert!(diagnostics[0].contains("out of order"));

        let chart = Chart {
            keys: 1,
            hit_objects: vec![HitObject {
                time: 100,
                end_time: 100,
                column: 0,
                is_hold: false,
            }],
            ..Chart::default()
        };
        let replay = Replay {
            keys: 1,
            events: vec![
                ReplayEvent {
                    time_ms: 90,
                    column: 0,
                    action: Action::Down,
                },
                ReplayEvent {
                    time_ms: 90,
                    column: 0,
                    action: Action::Up,
                },
                ReplayEvent {
                    time_ms: 110,
                    column: 0,
                    action: Action::Down,
                },
                ReplayEvent {
                    time_ms: 110,
                    column: 0,
                    action: Action::Up,
                },
            ],
        };
        let report = analyze_with_config(&chart, &replay, AnalysisConfig::default()).unwrap();
        assert_eq!(report.objects[0].error_ms, Some(-10));
    }
}
