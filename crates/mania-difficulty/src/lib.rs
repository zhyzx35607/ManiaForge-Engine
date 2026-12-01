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
    let n = chart.keys.max(1) as usize;
    let mut col = vec![0.0; n];
    let mut skills = [0.0; 7];
    let mut prev = vec![None; n];
    let mut total = 0.0;
    let mut last = 0;
    for o in &chart.hit_objects {
        let dt = (o.time - last).max(1) as f64;
        let decay = (-dt / 1000.0).exp();
        let c = o.column as usize;
        let strain = 1.0
            + if let Some(p) = prev[c] {
                (1000.0 / (dt.max((o.time - p) as f64))).sqrt()
            } else {
                0.0
            };
        col[c] = col[c] * decay + strain;
        total += strain;
        let same = prev[c].is_some_and(|p| o.time - p < 180);
        skills[0] += if same { strain } else { 0.0 };
        skills[1] += if same
            && chart
                .hit_objects
                .iter()
                .any(|x| x.time == o.time && x.column != o.column)
        {
            strain
        } else {
            0.0
        };
        skills[2] += if dt < 180.0 { strain } else { 0.0 };
        let simultaneous = chart
            .hit_objects
            .iter()
            .filter(|x| x.time == o.time)
            .count();
        skills[3] += if simultaneous == 2 { strain } else { 0.0 };
        skills[4] += if simultaneous >= 3 { strain } else { 0.0 };
        skills[5] += if dt < 90.0 { strain * 1.2 } else { 0.0 };
        if o.is_hold {
            skills[6] += 1.0 + (o.end_time - o.time).max(0) as f64 / 1000.0;
            if o.end_time > o.time {
                col[c] += 0.5
            }
        }
        prev[c] = Some(o.time);
        last = o.time;
    }
    let peak = col.iter().copied().fold(0.0, f64::max);
    let sr = (peak.max(total / (chart.hit_objects.len().max(1) as f64)) * 0.75).sqrt();
    let pp = sr.powf(2.2) * ((chart.hit_objects.len() as f64 / 1000.0).max(0.2)).powf(0.6);
    Difficulty {
        star_rating: sr,
        pp,
        jack: skills[0].sqrt(),
        chordjack: skills[1].sqrt(),
        stream: skills[2].sqrt(),
        jumpstream: skills[3].sqrt(),
        handstream: skills[4].sqrt(),
        tech: skills[5].sqrt(),
        ln: skills[6].sqrt(),
        column_strain: col,
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn density_and_holds_raise_rating() {
        let base="[General]\nMode:3\n[Difficulty]\nCircleSize:4\n[HitObjects]\n64,192,0,1,0\n192,192,500,1,0";
        let dense = format!(
            "[General]\nMode:3\n[Difficulty]\nCircleSize:4\n[HitObjects]\n{}",
            (0..20)
                .map(|i| format!("64,192,{},128,0,{}:0:0:0:0:", i * 50, i * 50 + 300))
                .collect::<Vec<_>>()
                .join("\n")
        );
        assert!(
            calculate(&mania_parser::parse(&dense).unwrap()).star_rating
                > calculate(&mania_parser::parse(base).unwrap()).star_rating
        );
    }
}
