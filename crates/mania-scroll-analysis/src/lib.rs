use mania_parser::{Chart, TimingPoint};
use serde::Serialize;
use std::{fmt, io::Read};

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Diagnostic {
    pub code: &'static str,
    pub point_index: Option<usize>,
    pub message: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct AnalysisError(pub Vec<Diagnostic>);
impl fmt::Display for AnalysisError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for (i, d) in self.0.iter().enumerate() {
            if i > 0 {
                writeln!(f)?;
            }
            write!(f, "{}: {}", d.code, d.message)?;
        }
        Ok(())
    }
}
impl std::error::Error for AnalysisError {}

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct Region {
    pub start_time_ms: f64,
    pub end_time_ms: Option<f64>,
    pub start_scroll: f64,
    pub end_scroll: Option<f64>,
    pub velocity: f64,
    pub beat_length_ms: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct ObjectAnalysis {
    pub object_index: usize,
    pub time_ms: i64,
    pub end_time_ms: i64,
    pub start_scroll: f64,
    pub end_scroll: f64,
    pub effective_velocity: f64,
    pub region_index: usize,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Analysis {
    pub schema_version: u8,
    pub regions: Vec<Region>,
    pub objects: Vec<ObjectAnalysis>,
    pub diagnostics: Vec<Diagnostic>,
}

#[derive(Clone, Debug)]
struct Event {
    time: f64,
    index: usize,
    beat: Option<f64>,
    velocity: Option<f64>,
}

impl Analysis {
    pub fn build(chart: &Chart) -> Result<Self, AnalysisError> {
        let mut errors = Vec::new();
        let mut events = Vec::<Event>::new();
        for (index, p) in chart.timing_points.iter().enumerate() {
            let valid_time = p.time.is_finite();
            if !valid_time {
                errors.push(Diagnostic {
                    code: "invalid-time",
                    point_index: Some(index),
                    message: "Timing point time must be finite".into(),
                });
                continue;
            }
            if p.uninherited {
                if !p.beat_length.is_finite() || p.beat_length <= 0.0 {
                    errors.push(Diagnostic {
                        code: "invalid-tempo",
                        point_index: Some(index),
                        message: "Uninherited beat length must be positive and finite".into(),
                    });
                } else {
                    events.push(Event {
                        time: p.time,
                        index,
                        beat: Some(p.beat_length),
                        velocity: None,
                    });
                }
            } else if !p.beat_length.is_finite() || p.beat_length >= 0.0 {
                errors.push(Diagnostic {
                    code: "invalid-inherited",
                    point_index: Some(index),
                    message: "Inherited beat length must be negative and finite".into(),
                });
            } else {
                let velocity = -100.0 / p.beat_length;
                if !velocity.is_finite() || velocity <= 0.0 {
                    errors.push(Diagnostic {
                        code: "invalid-velocity",
                        point_index: Some(index),
                        message: "Inherited velocity must be positive and finite".into(),
                    });
                } else {
                    events.push(Event {
                        time: p.time,
                        index,
                        beat: None,
                        velocity: Some(velocity),
                    });
                }
            }
        }
        events.sort_by(|a, b| a.time.total_cmp(&b.time).then(a.index.cmp(&b.index)));
        let tempos: Vec<_> = events.iter().filter(|e| e.beat.is_some()).collect();
        if tempos.is_empty() {
            errors.push(Diagnostic {
                code: "missing-tempo",
                point_index: None,
                message: "At least one valid uninherited timing point is required".into(),
            });
        }
        for pair in tempos.windows(2) {
            if pair[0].time == pair[1].time {
                errors.push(Diagnostic {
                    code: "ambiguous-tempo-boundary",
                    point_index: Some(pair[1].index),
                    message: "Multiple tempo points share a timestamp".into(),
                });
            }
        }
        // Multiple inherited points at one instant have a defined file-order precedence in osu!;
        // tempo/inherited coincidence is likewise deterministic and the inherited point applies.
        if !errors.is_empty() {
            return Err(AnalysisError(errors));
        }

        let mut boundaries = Vec::<(f64, f64, f64)>::new(); // time, beat length, velocity
        let mut tempo = tempos[0].beat.unwrap();
        let mut velocity = 1.0;
        // Seed the clock and velocity using all points at/before first tempo, and preserve
        // pre-tempo inherited state when present.
        let first_tempo = tempos[0].time;
        for e in events.iter().filter(|e| e.time <= first_tempo) {
            if let Some(v) = e.velocity {
                velocity = v;
            }
            if let Some(b) = e.beat {
                tempo = b;
            }
        }
        let mut idx = 0;
        while idx < events.len() && events[idx].time < first_tempo {
            idx += 1;
        }
        // Include boundaries from the first tempo onward; integrate old velocity up to each boundary.
        while idx < events.len() {
            let time = events[idx].time;
            let mut j = idx;
            while j < events.len() && events[j].time == time {
                if let Some(b) = events[j].beat {
                    tempo = b;
                }
                if let Some(v) = events[j].velocity {
                    velocity = v;
                }
                j += 1;
            }
            boundaries.push((time, tempo, velocity));
            idx = j;
        }
        if boundaries.is_empty() {
            boundaries.push((first_tempo, tempo, velocity));
        }
        // Coordinate origin is scroll=0 at first tempo. Recompute stable regions from that origin.
        let mut regions: Vec<Region> = Vec::with_capacity(boundaries.len());
        let mut scroll = 0.0;
        let mut prev_time = first_tempo;
        let mut previous_velocity = boundaries[0].2 * 1000.0 / boundaries[0].1;
        for (i, (time, beat, vel)) in boundaries.iter().copied().enumerate() {
            if time > first_tempo {
                scroll += (time - prev_time) * previous_velocity / 1000.0;
            }
            regions.push(Region {
                start_time_ms: time,
                end_time_ms: boundaries.get(i + 1).map(|b| b.0),
                start_scroll: scroll,
                end_scroll: None,
                velocity: vel * 1000.0 / beat,
                beat_length_ms: beat,
            });
            if !regions[i].velocity.is_finite() || regions[i].velocity <= 0.0 {
                errors.push(Diagnostic {
                    code: "invalid-effective-velocity",
                    point_index: None,
                    message: "Effective scroll velocity is non-finite or non-positive".into(),
                });
            }
            previous_velocity = regions[i].velocity;
            prev_time = time;
        }
        for i in 0..regions.len().saturating_sub(1) {
            regions[i].end_scroll = Some(regions[i + 1].start_scroll);
        }
        if !errors.is_empty() {
            return Err(AnalysisError(errors));
        }
        let mut objects = Vec::with_capacity(chart.hit_objects.len());
        let mut diagnostics = Vec::new();
        for (object_index, object) in chart.hit_objects.iter().enumerate() {
            if object.end_time < object.time {
                diagnostics.push(Diagnostic {
                    code: "invalid-object-range",
                    point_index: Some(object_index),
                    message: "Object end precedes its start; coordinates omitted".into(),
                });
                continue;
            }
            let region_index = region_at(&regions, object.time as f64);
            let end_region = region_at(&regions, object.end_time as f64);
            objects.push(ObjectAnalysis {
                object_index,
                time_ms: object.time,
                end_time_ms: object.end_time,
                start_scroll: time_to_scroll(&regions, object.time as f64).unwrap(),
                end_scroll: time_to_scroll(&regions, object.end_time as f64).unwrap(),
                effective_velocity: regions[region_index].velocity,
                region_index,
            });
            if end_region != region_index
                || regions[region_index..=end_region].iter().any(|r| {
                    r.end_time_ms.is_some_and(|boundary| {
                        boundary > object.time as f64 && boundary <= object.end_time as f64
                    })
                })
            {
                diagnostics.push(Diagnostic {
                    code: "object-spans-region",
                    point_index: Some(object_index),
                    message: "Object hold spans one or more timing or velocity region boundaries"
                        .into(),
                });
            }
        }
        diagnostics.sort_by(|a, b| a.point_index.cmp(&b.point_index).then(a.code.cmp(b.code)));
        Ok(Self {
            schema_version: 1,
            regions,
            objects,
            diagnostics,
        })
    }

    pub fn time_to_scroll(&self, time_ms: f64) -> Option<f64> {
        time_to_scroll(&self.regions, time_ms)
    }
    pub fn scroll_to_time(&self, scroll: f64) -> Option<f64> {
        if !scroll.is_finite() {
            return None;
        }
        let i = self
            .regions
            .partition_point(|r| r.start_scroll <= scroll)
            .saturating_sub(1);
        let region = self.regions.get(i)?;
        if region.velocity <= 0.0 {
            return None;
        }
        Some(region.start_time_ms + (scroll - region.start_scroll) / region.velocity * 1000.0)
    }
}

fn region_at(regions: &[Region], time: f64) -> usize {
    regions
        .partition_point(|r| r.start_time_ms <= time)
        .saturating_sub(1)
}
fn time_to_scroll(regions: &[Region], time: f64) -> Option<f64> {
    if !time.is_finite() {
        return None;
    }
    let i = region_at(regions, time);
    let r = regions.get(i)?;
    Some(r.start_scroll + (time - r.start_time_ms) * r.velocity / 1000.0)
}

pub fn analyze_json(input: &str) -> Result<Analysis, Box<dyn std::error::Error>> {
    let chart: Chart = serde_json::from_str(input)?;
    Ok(Analysis::build(&chart)?)
}

pub fn read_chart<R: Read>(mut reader: R) -> Result<Chart, Box<dyn std::error::Error>> {
    let mut input = String::new();
    reader.read_to_string(&mut input)?;
    Ok(serde_json::from_str(&input)?)
}

pub fn has_timing_points(chart: &Chart) -> bool {
    chart
        .timing_points
        .iter()
        .any(|p: &TimingPoint| p.uninherited)
}

#[cfg(test)]
mod tests {
    use super::*;
    use mania_parser::{HitObject, Metadata};

    fn chart(points: Vec<TimingPoint>, objects: Vec<HitObject>) -> Chart {
        Chart {
            version: 14,
            keys: 4,
            metadata: Metadata::default(),
            timing_points: points,
            hit_objects: objects,
            warnings: vec![],
        }
    }

    #[test]
    fn maps_constant_and_multiple_timing_velocity_regions() {
        let analysis = Analysis::build(&chart(
            vec![
                TimingPoint {
                    time: 0.0,
                    beat_length: 500.0,
                    uninherited: true,
                },
                TimingPoint {
                    time: 2000.0,
                    beat_length: 250.0,
                    uninherited: true,
                },
                TimingPoint {
                    time: 3000.0,
                    beat_length: -50.0,
                    uninherited: false,
                },
            ],
            vec![],
        ))
        .unwrap();
        assert_eq!(analysis.regions.len(), 3);
        assert!((analysis.time_to_scroll(1000.0).unwrap() - 2.0).abs() < 1e-10);
        assert!((analysis.time_to_scroll(3000.0).unwrap() - 8.0).abs() < 1e-10);
        for t in [-100.0, 0.0, 1500.0, 3000.0, 4000.0] {
            let s = analysis.time_to_scroll(t).unwrap();
            assert!((analysis.scroll_to_time(s).unwrap() - t).abs() < 1e-8);
        }
    }

    #[test]
    fn inherited_velocity_and_malformed_points_are_handled() {
        let a = Analysis::build(&chart(
            vec![
                TimingPoint {
                    time: 0.0,
                    beat_length: 500.0,
                    uninherited: true,
                },
                TimingPoint {
                    time: 1000.0,
                    beat_length: -25.0,
                    uninherited: false,
                },
            ],
            vec![HitObject {
                time: 500,
                end_time: 2000,
                column: 0,
                is_hold: true,
            }],
        ))
        .unwrap();
        assert!((a.regions[1].velocity - 8.0).abs() < 1e-10);
        assert!(a
            .diagnostics
            .iter()
            .any(|d| d.code == "object-spans-region"));
        let err = Analysis::build(&chart(
            vec![TimingPoint {
                time: f64::NAN,
                beat_length: 500.0,
                uninherited: true,
            }],
            vec![],
        ))
        .unwrap_err();
        assert!(err.0.iter().any(|d| d.code == "invalid-time"));
    }
}
