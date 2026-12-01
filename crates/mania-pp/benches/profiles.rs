use mania_pp::{CalculationInput, DifficultyAttributes, Judgments, Score};
use std::time::Instant;

fn main() {
    let start = Instant::now();
    let mut checksum = 0.0;
    for i in 0..100_000 {
        let total = 100 + i % 900;
        let miss = i % 5;
        let great = (total - miss) * 9 / 10;
        let perfect = total - miss - great;
        let input = CalculationInput {
            schema_version: 1,
            difficulty: DifficultyAttributes {
                star_rating: 1.0 + (i % 70) as f64 / 10.0,
                object_count: total,
                long_note_count: total / 10,
                density: (i % 30) as f64 / 10.0,
                chord: (i % 9) as f64 / 10.0,
                jack: (i % 13) as f64 / 10.0,
            },
            score: Score {
                accuracy: (perfect as f64 + great as f64 * 0.9 + miss as f64 * 0.0) / total as f64,
                misses: miss,
                max_combo: total - miss,
                judgments: Judgments {
                    perfect,
                    great,
                    good: 0,
                    ok: 0,
                    miss,
                },
            },
            rules: Default::default(),
        };
        checksum += input.calculate().expect("valid synthetic profile").total_pp;
    }
    println!(
        "profiles=100000 checksum={checksum:.9} elapsed_ms={}",
        start.elapsed().as_millis()
    );
}
