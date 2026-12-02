use mania_parser::{Chart, HitObject};
use mania_performance::{AnalysisRequest, SCHEMA_VERSION};
use std::{hint::black_box, time::Instant};

fn main() {
    for (profile, object_count, spacing_ms, burst) in [
        ("sparse", 500usize, 240i64, false),
        ("dense", 10_000usize, 80i64, false),
        ("burst_heavy", 10_000usize, 120i64, true),
    ] {
        let chart = chart(object_count, spacing_ms, burst);
        let request = AnalysisRequest {
            schema_version: SCHEMA_VERSION,
            chart,
            config: Default::default(),
            hit_statistics: None,
            performance_config: Default::default(),
        };
        let iterations = 20;
        let started = Instant::now();
        let mut rating_checksum = 0.0;
        for _ in 0..iterations {
            let report = request.analyze().expect("benchmark chart must be valid");
            rating_checksum += black_box(report.star_rating);
        }
        let elapsed = started.elapsed();
        println!(
            "profile={profile} objects={object_count} iterations={iterations} avg_ms={:.3} rating_checksum={rating_checksum:.9}",
            elapsed.as_secs_f64() * 1000.0 / iterations as f64
        );
    }
}

fn chart(object_count: usize, spacing_ms: i64, burst: bool) -> Chart {
    let hit_objects = (0..object_count)
        .map(|index| {
            let time = if burst {
                (index / 16) as i64 * spacing_ms + (index % 16) as i64 * 6
            } else {
                index as i64 * spacing_ms
            };
            let lane = ((index / if burst { 4 } else { 1 }) % 4) as u8;
            HitObject {
                time,
                end_time: time,
                column: lane,
                is_hold: false,
            }
        })
        .collect();
    Chart {
        keys: 4,
        hit_objects,
        ..Chart::default()
    }
}
