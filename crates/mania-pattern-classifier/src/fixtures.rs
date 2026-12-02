use mania_parser::{Chart, HitObject};

/// Produces stable charts for sparse, dense, and adversarial classifier workloads.
pub fn generate(profile: &str, count: usize) -> Result<Chart, String> {
    if count > 1_000_000 {
        return Err("event count exceeds 1000000".into());
    }
    if !matches!(profile, "sparse" | "dense" | "adversarial") {
        return Err("profile must be sparse, dense, or adversarial".into());
    }
    let stride = match profile {
        "sparse" => 1_000,
        "dense" => 25,
        _ => 10,
    };
    let hit_objects = (0..count)
        .map(|index| {
            let time = index as i64 * stride;
            let lane = if profile == "adversarial" {
                ((index.wrapping_mul(17).wrapping_add(index / 3)) % 4) as u8
            } else {
                (index % 4) as u8
            };
            let is_hold = profile == "adversarial" && index % 11 == 0;
            HitObject {
                time,
                end_time: if is_hold { time + 1_000 } else { time },
                column: lane,
                is_hold,
            }
        })
        .collect();
    Ok(Chart {
        keys: 4,
        hit_objects,
        ..Chart::default()
    })
}
