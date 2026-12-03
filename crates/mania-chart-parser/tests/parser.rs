use mania_chart_parser::{
    parse_report_with_limits, ChartEvent, DiagnosticCode, ParserLimits, Severity, StreamingParser,
};

const CHART: &str = "osu file format v14\n[General]\nMode: 3\n[Metadata]\nTitle: Fixture\n[Difficulty]\nCircleSize:4\n[TimingPoints]\n0,500,4,2,0,100,1,0\ninvalid timing\n[HitObjects]\n64,192,100,1,0\n192,192,200,128,0,900:0:0:0:0:\n256,192,300,128,0,250:0:0:0:0:";

#[test]
fn report_recovers_with_source_located_timing_and_hold_diagnostics() {
    let report = parse_report_with_limits(CHART, &ParserLimits::default());
    let chart = report.chart.unwrap();
    assert_eq!(chart.hit_objects.len(), 2);
    assert_eq!(chart.hit_objects[1].end_time, 900);
    assert_eq!(report.diagnostics.len(), 2);
    assert_eq!(report.diagnostics[0].code, DiagnosticCode::MalformedValue);
    assert_eq!(report.diagnostics[0].severity, Severity::Warning);
    assert!(report
        .diagnostics
        .iter()
        .all(|diagnostic| diagnostic.location.line > 0));
}

#[test]
fn streaming_and_batch_limits_reject_excesses() {
    let limits = ParserLimits {
        max_input_bytes: 24,
        ..ParserLimits::default()
    };
    let report = parse_report_with_limits(CHART, &limits);
    assert_eq!(report.diagnostics[0].code, DiagnosticCode::InputTooLarge);

    let limits = ParserLimits {
        max_events: 1,
        ..ParserLimits::default()
    };
    let report = parse_report_with_limits(CHART, &limits);
    assert!(report
        .diagnostics
        .iter()
        .any(|diagnostic| diagnostic.code == DiagnosticCode::EventLimit));

    let mut parser = StreamingParser::new(limits);
    let mut events = parser.push(CHART.as_bytes());
    events.extend(parser.finish());
    assert!(
        events
            .iter()
            .filter(|event| matches!(event, ChartEvent::Timing { .. } | ChartEvent::Note { .. }))
            .count()
            <= 1
    );
    assert!(parser.bytes_consumed() <= CHART.len());
}

#[test]
fn cli_json_serialization_is_repeatable() {
    let report = parse_report_with_limits(CHART, &ParserLimits::default());
    assert_eq!(
        serde_json::to_string(&report).unwrap(),
        serde_json::to_string(&report).unwrap()
    );
}
