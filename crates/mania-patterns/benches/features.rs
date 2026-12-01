use mania_parser::parse;
use mania_patterns::{classify, extract_features};
use std::time::Instant;

fn main() {
    for size in [1_000usize, 10_000, 100_000] {
        let mut source = "[General]\nMode:3\n[Difficulty]\nCircleSize:4\n[HitObjects]\n".to_owned();
        for i in 0..size {
            let lane = i % 4;
            let x = lane * 128 + 64;
            source.push_str(&format!("{x},192,{},1,0\n", i * 100));
        }
        let chart = parse(&source).expect("synthetic chart parses");
        let start = Instant::now();
        let features = extract_features(&chart, 500);
        let analysis = classify(&chart, 500);
        let elapsed = start.elapsed().as_secs_f64();
        println!("objects={size} seconds={elapsed:.6} objects_per_second={:.0} transitions={} segments={}", size as f64 / elapsed, features.lane_transitions.len(), analysis.segments.len());
    }
}
