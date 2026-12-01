use serde::{Deserialize, Serialize};
use std::{fmt, str::FromStr};

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct Metadata {
    pub title: String,
    pub artist: String,
    pub creator: String,
    pub version: String,
    pub source: String,
}
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq)]
pub struct TimingPoint {
    pub time: f64,
    pub beat_length: f64,
    pub uninherited: bool,
}
impl TimingPoint {
    pub fn bpm(&self) -> Option<f64> {
        (self.uninherited && self.beat_length > 0.0).then(|| 60000.0 / self.beat_length)
    }
    pub fn sv(&self) -> Option<f64> {
        (!self.uninherited && self.beat_length < 0.0).then(|| -100.0 / self.beat_length)
    }
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct HitObject {
    pub time: i64,
    pub end_time: i64,
    pub column: u8,
    pub is_hold: bool,
}
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct Chart {
    pub version: u8,
    pub keys: u8,
    pub metadata: Metadata,
    pub timing_points: Vec<TimingPoint>,
    pub hit_objects: Vec<HitObject>,
    pub warnings: Vec<String>,
}
#[derive(Debug)]
pub struct ParseError(pub String);
impl fmt::Display for ParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}
impl std::error::Error for ParseError {}
impl FromStr for Chart {
    type Err = ParseError;
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        parse(s)
    }
}
pub fn parse(input: &str) -> Result<Chart, ParseError> {
    let mut chart = Chart {
        version: 14,
        ..Chart::default()
    };
    let mut section = "";
    let mut mode = 0;
    for (line_no, raw) in input.lines().enumerate() {
        let l = raw.trim();
        if l.is_empty() || l.starts_with("//") {
            continue;
        }
        if l.starts_with("osu file format v") {
            chart.version = l
                .rsplit('v')
                .next()
                .and_then(|v| v.parse().ok())
                .unwrap_or(14);
            continue;
        }
        if l.starts_with('[') && l.ends_with(']') {
            section = &l[1..l.len() - 1];
            continue;
        }
        let result = (|| -> Result<(), String> {
            match section {
                "General" => {
                    if let Some((k, v)) = l.split_once(':') {
                        if k.trim() == "Mode" {
                            mode = v.trim().parse().map_err(|_| "invalid Mode")?
                        }
                    }
                }
                "Metadata" => {
                    if let Some((k, v)) = l.split_once(':') {
                        let v = v.trim().to_string();
                        match k.trim() {
                            "Title" => chart.metadata.title = v,
                            "Artist" => chart.metadata.artist = v,
                            "Creator" => chart.metadata.creator = v,
                            "Version" => chart.metadata.version = v,
                            "Source" => chart.metadata.source = v,
                            _ => {}
                        }
                    }
                }
                "Difficulty" => {
                    if let Some((k, v)) = l.split_once(':') {
                        if k.trim() == "CircleSize" {
                            chart.keys = v.trim().parse().map_err(|_| "invalid CircleSize")?
                        }
                    }
                }
                "TimingPoints" => {
                    let p: Vec<_> = l.split(',').collect();
                    if p.len() < 2 {
                        return Err("timing point needs time and beat length".into());
                    }
                    let t: f64 = p[0].parse().map_err(|_| "invalid timing time")?;
                    let b: f64 = p[1].parse().map_err(|_| "invalid beat length")?;
                    if !t.is_finite() || !b.is_finite() || b == 0.0 {
                        return Err("timing values must be finite and beat length nonzero".into());
                    }
                    let u = p.get(6).map(|v| v.trim() == "1").unwrap_or(true);
                    chart.timing_points.push(TimingPoint {
                        time: t,
                        beat_length: b,
                        uninherited: u,
                    })
                }
                "HitObjects" => {
                    let p: Vec<_> = l.split(',').collect();
                    if p.len() < 5 {
                        return Err("hit object needs five fields".into());
                    }
                    let x: f64 = p[0].parse().map_err(|_| "invalid x")?;
                    let time: i64 = p[2].parse().map_err(|_| "invalid hit time")?;
                    let ty: u16 = p[3].parse().map_err(|_| "invalid hit type")?;
                    if !x.is_finite() || !(0.0..512.0).contains(&x) {
                        return Err("x must be finite and in [0, 512)".into());
                    }
                    // Slider and spinner type bits are valid osu! objects, but
                    // they do not contribute notes to a mania chart.
                    let column = ((x * chart.keys as f64 / 512.0).floor() as i64)
                        .clamp(0, chart.keys.saturating_sub(1) as i64)
                        as u8;
                    let is_hold = ty & 128 != 0;
                    let is_note = ty & (1 | 128) != 0;
                    if p.len() < 5 + usize::from(is_hold) {
                        return Err("hit object is missing required fields".into());
                    }
                    if is_hold && p.len() < 6 {
                        return Err("hold object needs an end time".into());
                    }
                    if !is_note {
                        return Ok(());
                    }
                    let end = if is_hold {
                        p[5].split(':')
                            .next()
                            .unwrap_or("")
                            .parse()
                            .map_err(|_| "invalid hold end")?
                    } else {
                        time
                    };
                    if is_hold && end < time {
                        return Err("hold end precedes hit time".into());
                    }
                    if is_note {
                        chart.hit_objects.push(HitObject {
                            time,
                            end_time: end,
                            column,
                            is_hold,
                        })
                    }
                }
                _ => {}
            }
            Ok(())
        })();
        if let Err(e) = result {
            chart.warnings.push(format!("line {}: {}", line_no + 1, e));
        }
    }
    if mode != 3 {
        return Err(ParseError("beatmap mode is not osu!mania (Mode: 3)".into()));
    }
    if !(1..=18).contains(&chart.keys) {
        return Err(ParseError("CircleSize must be between 1 and 18".into()));
    }
    chart
        .timing_points
        .sort_by(|a, b| a.time.total_cmp(&b.time));
    chart.hit_objects.sort_by_key(|o| o.time);
    Ok(chart)
}
pub fn serialize(chart: &Chart) -> String {
    let mut s=format!("osu file format v{}\n\n[General]\nMode: 3\n\n[Metadata]\nTitle:{}\nArtist:{}\nCreator:{}\nVersion:{}\nSource:{}\n\n[Difficulty]\nCircleSize:{}\n\n[TimingPoints]\n",chart.version,chart.metadata.title,chart.metadata.artist,chart.metadata.creator,chart.metadata.version,chart.metadata.source,chart.keys);
    for t in &chart.timing_points {
        s.push_str(&format!(
            "{},{},4,2,0,100,{},0\n",
            t.time,
            t.beat_length,
            if t.uninherited { 1 } else { 0 }
        ));
    }
    s.push_str("\n[HitObjects]\n");
    for o in &chart.hit_objects {
        let ty = if o.is_hold { 128 } else { 1 };
        let tail = if o.is_hold {
            format!(",{}:0:0:0:0:", o.end_time)
        } else {
            String::new()
        };
        s.push_str(
            &format!(
                "{},{}, {},{},0{}\n",
                (f64::from(o.column) + 0.5) * 512.0 / f64::from(chart.keys),
                192,
                o.time,
                ty,
                tail
            )
            .replace(", ", ","),
        );
    }
    s
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn parses_mapping_hold_and_timing() {
        let s="osu file format v14\n[General]\nMode: 3\n[Difficulty]\nCircleSize:4\n[TimingPoints]\n0,500,4,2,0,100,1,0\n1000,-50,4,2,0,100,0,0\n[HitObjects]\n64,192,100,1,0\n192,192,200,128,0,900:0:0:0:0:";
        let c = parse(s).unwrap();
        assert_eq!(c.hit_objects[1].column, 1);
        assert!(c.hit_objects[1].is_hold);
        assert_eq!(c.timing_points[0].bpm(), Some(120.));
        assert_eq!(c.timing_points[1].sv(), Some(2.));
    }
    #[test]
    fn recovers_bad_lines() {
        let c = parse("[General]\nMode:3\n[Difficulty]\nCircleSize:4\n[HitObjects]\nbad").unwrap();
        assert_eq!(c.warnings.len(), 1);
    }

    #[test]
    fn rejects_incomplete_holds_and_preserves_delimiters_in_metadata() {
        let chart = parse("[General]\nMode:3\n[Metadata]\nTitle: A: B\n[Difficulty]\nCircleSize:4\n[HitObjects]\n64,192,100,128,0").unwrap();
        assert_eq!(chart.metadata.title, "A: B");
        assert_eq!(chart.hit_objects.len(), 0);
        assert_eq!(chart.warnings.len(), 1);
    }
}
