use mania_parser::{Chart, HitObject};
use mania_pattern_classifier::windowed::{self, Config};
use std::time::Instant;

fn chart_from_lanes(lanes: &[u8], spacing_ms: i64) -> Chart {
    Chart {
        keys: 4,
        hit_objects: lanes
            .iter()
            .enumerate()
            .map(|(index, &column)| {
                let time = index as i64 * spacing_ms;
                HitObject {
                    time,
                    end_time: time,
                    column,
                    is_hold: false,
                }
            })
            .collect(),
        ..Chart::default()
    }
}

fn report_case(name: &str, chart: Chart) {
    let event_count = chart.hit_objects.len();
    let baseline = windowed::classify(&chart, &Config::default()).expect("valid generated chart");
    let repeated = windowed::classify(&chart, &Config::default()).expect("valid generated chart");
    assert_eq!(
        serde_json::to_vec(&baseline).expect("serializable report"),
        serde_json::to_vec(&repeated).expect("serializable report"),
        "classification labels and feature scores must be stable across runs"
    );
    let started = Instant::now();
    let report = windowed::classify(&chart, &Config::default()).expect("valid generated chart");
    let elapsed = started.elapsed();
    let throughput = event_count as f64 / elapsed.as_secs_f64();
    println!(
        "{name}: events={event_count} windows={} segments={} elapsed_ms={:.3} events_per_second={throughput:.0} classifications={:?}",
        report.windows.len(),
        report.segments.len(),
        elapsed.as_secs_f64() * 1_000.0,
        report.summary,
    );
}

fn main() {
    for repetitions in [2_500, 25_000] {
        report_case(
            &format!("jack-{repetitions}"),
            chart_from_lanes(&vec![0; repetitions], 100),
        );
        let stream: Vec<u8> = (0..repetitions).map(|index| (index % 4) as u8).collect();
        report_case(
            &format!("stream-{repetitions}"),
            chart_from_lanes(&stream, 100),
        );
        let chord: Vec<u8> = (0..repetitions).map(|index| (index % 2) as u8).collect();
        let mut chord_chart = chart_from_lanes(&chord, 100);
        for pair in chord_chart.hit_objects.as_chunks_mut::<2>().0 {
            pair[1].time = pair[0].time;
            pair[1].end_time = pair[0].time;
        }
        chord_chart
            .hit_objects
            .sort_by_key(|event| (event.time, event.column));
        report_case(&format!("chord-{repetitions}"), chord_chart);
        let trill: Vec<u8> = (0..repetitions).map(|index| (index % 2) as u8).collect();
        report_case(
            &format!("trill-{repetitions}"),
            chart_from_lanes(&trill, 100),
        );
    }
}
