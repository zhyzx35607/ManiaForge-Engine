use mania_pattern_features::{extract_events, ExtractionConfig, NoteEvent, NoteKind};
use std::time::Instant;

fn main() {
    for count in [10_000usize, 100_000, 500_000] {
        let events: Vec<_> = (0..count)
            .map(|index| {
                let time = index as i64 * 125;
                NoteEvent {
                    time,
                    end_time: if index % 97 == 0 { time + 500 } else { time },
                    lane: ((index / 3 + index % 5) % 4) as u8,
                    kind: if index % 97 == 0 {
                        NoteKind::Hold
                    } else {
                        NoteKind::Tap
                    },
                    source_offset: index,
                }
            })
            .collect();
        let started = Instant::now();
        let report = extract_events(
            &events,
            &ExtractionConfig::default(),
            "synthetic",
            Vec::new(),
        )
        .expect("valid synthetic chart");
        let elapsed = started.elapsed();
        let rate = count as f64 / elapsed.as_secs_f64();
        println!(
            "notes={count} windows={} elapsed_ms={} notes_per_second={rate:.0}",
            report.features.len(),
            elapsed.as_millis()
        );
    }
}
