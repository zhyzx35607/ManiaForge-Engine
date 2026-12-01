use mania_parser::Chart;
use serde::Serialize;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Skill {
    Jack,
    Chordjack,
    Jumpstream,
    Handstream,
    Technical,
    SvGimmick,
    LnInverse,
}
#[derive(Clone, Debug, Serialize)]
pub struct Segment {
    pub start_time: i64,
    pub end_time: i64,
    pub skill: Skill,
    pub intensity: f64,
}
#[derive(Clone, Debug, Serialize)]
pub struct Analysis {
    pub segments: Vec<Segment>,
    pub left_hand_load: f64,
    pub right_hand_load: f64,
    pub left_hand_balance: f64,
    pub right_hand_balance: f64,
    pub finger_load: Vec<f64>,
}

/// Classifies fixed-duration windows using note rate, repetition, chord size, holds, and SV changes.
pub fn classify(chart: &Chart, window_ms: i64) -> Analysis {
    let keys = usize::from(chart.keys.max(1));
    let midpoint = keys.div_ceil(2);
    let mut finger_load = vec![0.0; keys];
    let (mut left, mut right) = (0.0, 0.0);
    for object in &chart.hit_objects {
        let col = usize::from(object.column).min(keys - 1);
        let duration = if object.is_hold {
            (object.end_time - object.time).max(0) as f64 / 1000.0
        } else {
            0.0
        };
        let load = 1.0 + duration.min(4.0) * 0.25;
        finger_load[col] += load;
        if col < midpoint {
            left += load
        } else {
            right += load
        }
    }
    let total = left + right;
    let (left_balance, right_balance) = if total > 0.0 {
        (left / total, right / total)
    } else {
        (0.5, 0.5)
    };
    let mut segments = Vec::new();
    if let (Some(first), Some(last)) = (chart.hit_objects.first(), chart.hit_objects.last()) {
        let width = window_ms.max(1);
        let mut start = first.time.div_euclid(width) * width;
        while start <= last.time {
            let end = start.saturating_add(width);
            let notes: Vec<_> = chart
                .hit_objects
                .iter()
                .filter(|o| o.time >= start && o.time < end)
                .collect();
            if !notes.is_empty() {
                let mut counts = vec![0usize; keys];
                let mut holds = 0;
                for note in &notes {
                    counts[usize::from(note.column).min(keys - 1)] += 1;
                    holds += usize::from(note.is_hold);
                }
                let repeated =
                    counts.iter().copied().max().unwrap_or(0) as f64 / notes.len() as f64;
                let mut chord_count = 0;
                let mut note_index = 0;
                while note_index < notes.len() {
                    let mut group_end = note_index + 1;
                    while group_end < notes.len() && notes[group_end].time == notes[note_index].time
                    {
                        group_end += 1;
                    }
                    if group_end - note_index > 1 {
                        chord_count += group_end - note_index;
                    }
                    note_index = group_end;
                }
                let rate = notes.len() as f64 * 1000.0 / width as f64;
                let sv = chart
                    .timing_points
                    .iter()
                    .any(|p| p.time >= start as f64 && p.time < end as f64 && p.sv().is_some());
                let skill = if holds * 2 >= notes.len() {
                    Skill::LnInverse
                } else if sv {
                    Skill::SvGimmick
                } else if repeated >= 0.55 && notes.len() >= 4 {
                    if chord_count > 0 {
                        Skill::Chordjack
                    } else {
                        Skill::Jack
                    }
                } else if rate >= 8.0 && notes.len() >= 8 {
                    if rate >= 12.0 {
                        Skill::Handstream
                    } else {
                        Skill::Jumpstream
                    }
                } else if repeated >= 0.35 {
                    Skill::Technical
                } else if rate >= 5.0 {
                    Skill::Jumpstream
                } else {
                    Skill::Technical
                };
                segments.push(Segment {
                    start_time: start.max(first.time),
                    end_time: end.min(last.time.saturating_add(1)),
                    skill,
                    intensity: rate * (1.0 + repeated),
                });
            }
            start = end;
        }
    }
    Analysis {
        segments,
        left_hand_load: left,
        right_hand_load: right,
        left_hand_balance: left_balance,
        right_hand_balance: right_balance,
        finger_load,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reports_pattern_segments_and_hand_load() {
        let chart = mania_parser::parse("[General]\nMode:3\n[Difficulty]\nCircleSize:4\n[HitObjects]\n64,192,0,1,0\n64,192,100,1,0\n64,192,200,1,0\n64,192,300,1,0\n448,192,400,1,0").unwrap();
        let result = classify(&chart, 500);
        assert_eq!(result.segments[0].skill, Skill::Jack);
        assert!(result.left_hand_load > result.right_hand_load);
        assert_eq!(result.finger_load.len(), 4);
    }
}
