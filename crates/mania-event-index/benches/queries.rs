use mania_event_index::{ChartEvent, EventIndex, TimeRange};
use std::hint::black_box;
use std::time::Instant;

fn main() {
    for size in [1_000usize, 10_000, 100_000, 1_000_000] {
        let events: Vec<_> = (0..size)
            .map(|i| ChartEvent {
                time_ms: (i / 4) as i64,
                lane: (i % 4) as u8,
                kind: 0,
            })
            .collect();
        let start = Instant::now();
        let index = EventIndex::build(&events, 4).unwrap();
        let build = start.elapsed();
        let range = TimeRange::inclusive((size / 8) as i64, (size / 8 + 250) as i64);
        let iterations = 2_000;
        let start = Instant::now();
        for _ in 0..iterations {
            black_box(index.query(range, Some(2)).unwrap());
        }
        let indexed = start.elapsed() / iterations;
        let start = Instant::now();
        for _ in 0..iterations {
            black_box(
                events
                    .iter()
                    .enumerate()
                    .filter(|(_, event)| {
                        event.lane == 2
                            && event.time_ms >= range.start_ms
                            && event.time_ms <= range.end_ms
                    })
                    .map(|(i, _)| i)
                    .collect::<Vec<_>>(),
            );
        }
        let linear = start.elapsed() / iterations;
        println!(
            "events={size} index_build={build:?} indexed_query={indexed:?} linear_scan={linear:?}"
        );
    }
}
