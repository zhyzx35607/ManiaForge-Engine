use mania_parser::Chart;
use serde::Serialize;

#[derive(Clone, Debug, Serialize)]
pub struct Difficulty {
    pub star_rating: f64,
    pub pp: f64,
    pub jack: f64,
    pub chordjack: f64,
    pub stream: f64,
    pub jumpstream: f64,
    pub handstream: f64,
    pub tech: f64,
    pub ln: f64,
    pub column_strain: Vec<f64>,
}

pub fn calculate(chart: &Chart) -> Difficulty {
    let keys = chart.keys.max(1) as usize;
    let mut columns = vec![0.0_f64; keys];
    let mut previous: Vec<Option<i64>> = vec![None; keys];
    let mut skill_peaks = [0.0_f64; 7];
    let mut skill_current = [0.0_f64; 7];
    let mut previous_time = 0_i64;
    let mut total = 0.0;
    let mut index = 0;

    while index < chart.hit_objects.len() {
        let time = chart.hit_objects[index].time;
        let mut end = index + 1;
        while end < chart.hit_objects.len() && chart.hit_objects[end].time == time {
            end += 1;
        }
        let interval = (time - previous_time).max(1) as f64;
        let decay = (-interval / 1000.0).exp();
        for strain in &mut skill_current {
            *strain *= decay;
        }

        let chord_size = end - index;
        for object in &chart.hit_objects[index..end] {
            let column = usize::from(object.column).min(keys - 1);
            let gap: f64 =
                previous[column].map_or(1000.0, |last| time.saturating_sub(last).max(1) as f64);
            let note_strain = 1.0 + (1000.0 / gap).sqrt();
            columns[column] = columns[column] * decay + note_strain;
            total += note_strain;

            if previous[column].is_some() && gap <= 180.0 {
                skill_current[0] += note_strain;
                if chord_size > 1 {
                    skill_current[1] += note_strain;
                }
            }
            if gap <= 180.0 {
                skill_current[2] += note_strain;
            }
            if chord_size == 2 {
                skill_current[3] += note_strain;
            } else if chord_size >= 3 {
                skill_current[4] += note_strain;
            }
            if previous[column].is_some() && gap < 90.0 {
                skill_current[5] += note_strain * (1.0 + (90.0 - gap) / 90.0);
            }
            if object.is_hold {
                let duration = (object.end_time - object.time).max(0) as f64;
                skill_current[6] += 1.0 + duration / 1000.0;
                columns[column] += 0.5 * (duration / 1000.0).min(4.0);
            }
            previous[column] = Some(time);
        }
        for (peak, current) in skill_peaks.iter_mut().zip(skill_current) {
            *peak = peak.max(current);
        }
        previous_time = time;
        index = end;
    }

    let peak = columns.iter().copied().fold(0.0, f64::max);
    let count = chart.hit_objects.len() as f64;
    let density = total / count.max(1.0);
    let sr = (0.7 * peak + 0.3 * density).sqrt();
    let length_bonus = (1.0 + count / 1500.0).ln_1p();
    let pp = sr.powf(2.2) * length_bonus * (1.0 + skill_peaks[5] / count.max(1.0)).sqrt();
    let skill = |index: usize| skill_peaks[index].sqrt();

    Difficulty {
        star_rating: sr,
        pp,
        jack: skill(0),
        chordjack: skill(1),
        stream: skill(2),
        jumpstream: skill(3),
        handstream: skill(4),
        tech: skill(5),
        ln: skill(6),
        column_strain: columns,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn density_chords_and_holds_affect_outputs() {
        let parse = |objects: &str| {
            mania_parser::parse(&format!(
                "[General]\nMode:3\n[Difficulty]\nCircleSize:4\n[HitObjects]\n{objects}"
            ))
            .unwrap()
        };
        let sparse = calculate(&parse("64,192,0,1,0\n192,192,500,1,0"));
        let dense = calculate(&parse(
            "64,192,0,128,0,1000:0:0:0:0:\n192,192,100,1,0\n320,192,100,1,0\n448,192,100,1,0",
        ));
        assert!(dense.star_rating > sparse.star_rating);
        assert!(dense.handstream > 0.0);
        assert!(dense.ln > 0.0);
        assert!(dense.pp > 0.0);
    }
}
