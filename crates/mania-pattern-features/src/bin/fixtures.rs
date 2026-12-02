use mania_parser::{serialize, Chart, HitObject};
use std::{env, fs};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = env::args().skip(1);
    let output_dir = args.next().unwrap_or_else(|| "synthetic-charts".into());
    let counts = args
        .map(|count| count.parse::<usize>())
        .collect::<Result<Vec<_>, _>>()?;
    let counts = if counts.is_empty() {
        vec![10_000, 100_000, 500_000]
    } else {
        counts
    };
    fs::create_dir_all(&output_dir)?;
    for count in counts {
        let chart = Chart {
            version: 14,
            keys: 4,
            hit_objects: (0..count)
                .map(|index| {
                    let time = index as i64 * 125;
                    HitObject {
                        time,
                        end_time: if index % 97 == 0 { time + 500 } else { time },
                        column: ((index / 3 + index % 5) % 4) as u8,
                        is_hold: index % 97 == 0,
                    }
                })
                .collect(),
            ..Chart::default()
        };
        let path = format!("{output_dir}/chart-{count}.osu");
        fs::write(&path, serialize(&chart))?;
        eprintln!("generated {count} events at {path}");
    }
    Ok(())
}
