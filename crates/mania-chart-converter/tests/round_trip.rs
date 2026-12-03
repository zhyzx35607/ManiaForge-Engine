use mania_chart_converter::{
    convert_detailed, export, import, FieldDisposition, Format, LossPolicy, Severity,
};

#[test]
fn synthetic_osu_round_trips_through_canonical_json_deterministically() {
    let source = include_str!("../fixtures/synthetic.osu");
    let first = import(source, Format::Osu).expect("synthetic osu chart should parse");
    let second = import(source, Format::Osu).expect("repeated parse should succeed");

    let first_json = export(&first.chart, Format::Json).expect("canonical JSON export");
    let second_json = export(&second.chart, Format::Json).expect("repeated canonical export");
    assert_eq!(first_json, second_json);

    let restored = import(&first_json, Format::Json).expect("canonical JSON should parse");
    assert_eq!(restored.chart.to_chart(), first.chart.to_chart());
    assert_eq!(
        restored.chart.timing_points, first.chart.timing_points,
        "timing points must survive the format round trip"
    );
    assert_eq!(
        restored.chart.hit_objects, first.chart.hit_objects,
        "tap and hold placement must survive the format round trip"
    );
}

#[test]
fn unsupported_osu_event_has_a_field_level_loss_diagnostic() {
    let source = format!(
        "{}\n64,192,300,2,0,B|128:192|1,1,100,100|0|0:0|0:0:0:0:\n",
        include_str!("../fixtures/unsupported.osu").trim_end()
    );
    let report = import(&source, Format::Osu).expect("supported notes remain readable");

    let diagnostic = report
        .diagnostics
        .iter()
        .find(|diagnostic| diagnostic.field == "hit_object.type")
        .expect("unsupported slider must be reported");
    assert_eq!(diagnostic.severity, Severity::Warning);
    assert!(diagnostic.line.is_some());
    assert_eq!(
        diagnostic.disposition,
        mania_chart_converter::FieldDisposition::Lossy
    );
}

#[test]
fn osu_to_stepmania_reports_timing_quantization_and_metadata_losses() {
    let outcome = convert_detailed(
        include_str!("../fixtures/synthetic.osu"),
        Format::Osu,
        Format::Sm,
        LossPolicy::default(),
    )
    .expect("supported chart can be converted with warnings");

    let output = outcome.output.expect("four-key chart should encode");
    let diagnostics = &outcome.report.diagnostics;
    assert_eq!(outcome.report.target_format, Some(Format::Sm));
    assert!(diagnostics.iter().any(|diagnostic| {
        diagnostic.field == "metadata.creator" && diagnostic.disposition == FieldDisposition::Lossy
    }));
    assert!(diagnostics.iter().any(|diagnostic| {
        diagnostic.field == "hit_objects.time" && diagnostic.message.contains("quantized")
    }));
    let restored = import(&output, Format::Sm).expect("generated StepMania chart should parse");
    assert_eq!(restored.chart.keys, 4);
    assert_eq!(restored.chart.hit_objects.len(), 2);
}
