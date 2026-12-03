use mania_parser::{Chart, HitObject};
use mania_replay_analysis::{analyze_with_config, Action, AnalysisConfig, Replay, ReplayEvent};
use std::{hint::black_box, time::Instant};

/// Deterministic end-to-end matching workload. Build the inputs once so the
/// measured interval covers alignment and metrics rather than fixture creation.
fn main() {
    for size in [1_000usize, 10_000, 100_000] {
        let mut objects = Vec::with_capacity(size);
        let mut events = Vec::with_capacity(size * 2);
        for index in 0..size {
            let time = 500 + index as i64 * 8;
            let column = (index % 5) as u8;
            objects.push(HitObject {
                time,
                end_time: time,
                column,
                is_hold: false,
            });
            events.push(ReplayEvent {
                time_ms: time,
                column,
                action: Action::Down,
            });
            events.push(ReplayEvent {
                time_ms: time,
                column,
                action: Action::Up,
            });
        }
        let chart = Chart {
            keys: 5,
            hit_objects: objects,
            ..Chart::default()
        };
        let replay = Replay { keys: 5, events };

        // Warm-up also verifies that the deterministic fixture is accepted.
        let report = analyze_with_config(&chart, &replay, AnalysisConfig::default())
            .expect("synthetic replay should analyze");
        assert_eq!(report.counts.great, size);
        assert_eq!(report.counts.miss, 0);

        let iterations = (100_000 / size).max(3);
        let start = Instant::now();
        for _ in 0..iterations {
            black_box(
                analyze_with_config(&chart, &replay, AnalysisConfig::default())
                    .expect("synthetic replay should analyze"),
            );
        }
        let elapsed = start.elapsed();
        let per_run = elapsed / iterations as u32;
        println!(
            "objects={size} replay_events={} iterations={iterations} analysis={per_run:?} throughput={:.0} objects/s",
            size * 2,
            size as f64 / per_run.as_secs_f64()
        );
    }
}
