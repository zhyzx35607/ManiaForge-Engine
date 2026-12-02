use super::{ChartEvent, EventChart};
use serde::Serialize;

#[derive(Clone, Debug)]
pub struct EngineConfig {
    pub section_ms: i64,
    pub decay_ms: f64,
    pub weights: SkillWeights,
    pub normalization: f64,
}

#[derive(Clone, Copy, Debug)]
pub struct SkillWeights {
    pub speed: f64,
    pub jack: f64,
    pub chord: f64,
    pub coordination: f64,
}

impl Default for EngineConfig {
    fn default() -> Self {
        Self {
            section_ms: 400,
            decay_ms: 1000.0,
            weights: SkillWeights {
                speed: 1.0,
                jack: 1.0,
                chord: 1.0,
                coordination: 1.0,
            },
            normalization: 1.0,
        }
    }
}

impl EngineConfig {
    pub fn validate(&self) -> Result<(), String> {
        let weights = [
            self.weights.speed,
            self.weights.jack,
            self.weights.chord,
            self.weights.coordination,
        ];
        if self.section_ms <= 0
            || !self.decay_ms.is_finite()
            || self.decay_ms <= 0.0
            || !self.normalization.is_finite()
            || self.normalization <= 0.0
            || weights
                .iter()
                .any(|weight| !weight.is_finite() || *weight < 0.0)
            || weights.iter().all(|weight| *weight == 0.0)
        {
            return Err("section and decay intervals and normalization must be positive, with finite nonnegative weights not all zero".into());
        }
        Ok(())
    }
}

#[derive(Clone, Debug, Serialize)]
pub struct SkillRating {
    pub speed: f64,
    pub jack: f64,
    pub chord: f64,
    pub coordination: f64,
}

#[derive(Clone, Debug, Serialize)]
pub struct EventStrain {
    pub event_index: usize,
    pub time_ms: i64,
    pub lane: u8,
    pub speed: f64,
    pub jack: f64,
    pub chord: f64,
    pub coordination: f64,
    pub lane_strain: f64,
}

#[derive(Clone, Debug, Serialize)]
pub struct SectionReport {
    pub start_ms: i64,
    pub event_count: usize,
    pub speed: f64,
    pub jack: f64,
    pub chord: f64,
    pub coordination: f64,
    pub dominant_skill: &'static str,
    pub event_indices: Vec<usize>,
}

#[derive(Clone, Debug, Serialize)]
pub struct DifficultyReport {
    pub schema_version: u32,
    pub algorithm: &'static str,
    pub event_count: usize,
    pub star_rating: f64,
    pub aggregate_difficulty: AggregateDifficulty,
    pub skills: SkillRating,
    pub lane_strain: Vec<f64>,
    pub event_strain: Vec<EventStrain>,
    pub sections: Vec<SectionReport>,
}

#[derive(Clone, Debug, Serialize)]
pub struct AggregateDifficulty {
    pub density: f64,
    pub chord: f64,
    pub jack: f64,
    pub coordination: f64,
}

pub fn analyze_events(
    chart: &EventChart,
    config: &EngineConfig,
) -> Result<DifficultyReport, String> {
    config.validate()?;
    chart.validate()?;
    let mut ordered: Vec<(usize, &ChartEvent)> = chart.events.iter().enumerate().collect();
    ordered.sort_by_key(|(index, event)| (event.start_ms(), event.lane(), *index));
    let mut lane_last = vec![None::<i64>; usize::from(chart.lanes)];
    let mut lane_strain = vec![0.0; usize::from(chart.lanes)];
    let mut event_strain = Vec::with_capacity(ordered.len());
    let mut sections = Vec::new();
    let mut last_lane = None;
    let mut cursor = 0;
    while cursor < ordered.len() {
        let section_start = ordered[cursor].1.start_ms() / config.section_ms * config.section_ms;
        let section_end = section_start.saturating_add(config.section_ms);
        let mut section = SectionReport {
            start_ms: section_start,
            event_count: 0,
            speed: 0.0,
            jack: 0.0,
            chord: 0.0,
            coordination: 0.0,
            dominant_skill: "speed",
            event_indices: Vec::new(),
        };
        while cursor < ordered.len()
            && (ordered[cursor].1.start_ms() < section_end || section_end == i64::MAX)
        {
            let time = ordered[cursor].1.start_ms();
            let mut end = cursor + 1;
            while end < ordered.len() && ordered[end].1.start_ms() == time {
                end += 1;
            }
            let chord_size = end - cursor;
            for &(index, event) in &ordered[cursor..end] {
                let lane = usize::from(event.lane());
                let gap = lane_last[lane].map_or(config.decay_ms, |previous| {
                    time.saturating_sub(previous).max(1) as f64
                });
                let speed = (1000.0 / gap).min(20.0);
                lane_strain[lane] = lane_strain[lane] * (-gap / config.decay_ms).exp() + speed;
                let jack = if lane_last[lane].is_some() {
                    speed.sqrt()
                } else {
                    0.0
                };
                let chord = chord_size.saturating_sub(1) as f64 / f64::from(chart.lanes);
                let coordination = last_lane.map_or(0.0, |previous: f64| {
                    (previous - f64::from(event.lane())).abs()
                        / f64::from(chart.lanes.saturating_sub(1).max(1))
                });
                section.speed += lane_strain[lane];
                section.jack += jack;
                section.chord += chord;
                section.coordination += coordination;
                section.event_indices.push(index);
                event_strain.push(EventStrain {
                    event_index: index,
                    time_ms: time,
                    lane: event.lane(),
                    speed,
                    jack,
                    chord,
                    coordination,
                    lane_strain: lane_strain[lane],
                });
                lane_last[lane] = Some(time);
                last_lane = Some(f64::from(event.lane()));
                if let ChartEvent::Hold { end_ms, .. } = event {
                    let remaining = end_ms.saturating_sub(time) as f64;
                    lane_strain[lane] += (remaining / config.decay_ms).min(2.0) * 0.25;
                }
            }
            section.event_count += chord_size;
            cursor = end;
        }
        let norm = (section.event_count.max(1) as f64).sqrt();
        section.speed /= norm;
        section.jack /= norm;
        section.chord /= norm;
        section.coordination /= norm;
        let values = [
            section.speed,
            section.jack,
            section.chord,
            section.coordination,
        ];
        let names = ["speed", "jack", "chord", "coordination"];
        section.dominant_skill = names[values
            .iter()
            .enumerate()
            .max_by(|a, b| a.1.total_cmp(b.1))
            .map_or(0, |(index, _)| index)];
        sections.push(section);
    }
    let peaks = [0, 1, 2, 3].map(|skill| {
        sections
            .iter()
            .map(|section| match skill {
                0 => section.speed,
                1 => section.jack,
                2 => section.chord,
                _ => section.coordination,
            })
            .fold(0.0_f64, f64::max)
    });
    let raw = [
        config.weights.speed,
        config.weights.jack,
        config.weights.chord,
        config.weights.coordination,
    ];
    let skills = SkillRating {
        speed: peaks[0] * raw[0] / config.normalization,
        jack: peaks[1] * raw[1] / config.normalization,
        chord: peaks[2] * raw[2] / config.normalization,
        coordination: peaks[3] * raw[3] / config.normalization,
    };
    let aggregate_difficulty = AggregateDifficulty {
        density: skills.speed,
        chord: skills.chord,
        jack: skills.jack,
        coordination: skills.coordination,
    };
    let star_rating = (skills.speed.powi(2)
        + skills.jack.powi(2)
        + skills.chord.powi(2)
        + skills.coordination.powi(2))
    .sqrt();
    Ok(DifficultyReport {
        schema_version: 1,
        algorithm: "maniaforge-event-strain-v1",
        event_count: ordered.len(),
        star_rating,
        aggregate_difficulty,
        skills,
        lane_strain,
        event_strain,
        sections,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn chart(events: Vec<ChartEvent>) -> EventChart {
        EventChart { lanes: 4, events }
    }

    #[test]
    fn ordering_chords_holds_decay_and_rating_are_deterministic() {
        let events = vec![
            ChartEvent::Hold {
                start_ms: 0,
                end_ms: 400,
                lane: 0,
            },
            ChartEvent::Note {
                time_ms: 200,
                lane: 1,
            },
            ChartEvent::Note {
                time_ms: 200,
                lane: 2,
            },
            ChartEvent::Note {
                time_ms: 400,
                lane: 0,
            },
        ];
        let input = chart(events);
        let config = EngineConfig::default();
        let first = analyze_events(&input, &config).unwrap();
        let second = analyze_events(&input, &config).unwrap();
        assert_eq!(
            serde_json::to_string(&first).unwrap(),
            serde_json::to_string(&second).unwrap()
        );
        assert_eq!(
            first
                .event_strain
                .iter()
                .map(|event| event.time_ms)
                .collect::<Vec<_>>(),
            vec![0, 200, 200, 400]
        );
        assert!(first
            .event_strain
            .iter()
            .filter(|event| event.time_ms == 200)
            .all(|event| event.chord > 0.0));
        assert!(first.lane_strain[0] > 0.0);
        assert!(first.star_rating.is_finite());
    }

    #[test]
    fn rejects_overlapping_hold_and_same_lane_simultaneous_notes() {
        let overlap = chart(vec![
            ChartEvent::Hold {
                start_ms: 10,
                end_ms: 30,
                lane: 0,
            },
            ChartEvent::Note {
                time_ms: 20,
                lane: 0,
            },
        ]);
        assert!(overlap.validate().is_err());
        let duplicate = chart(vec![
            ChartEvent::Note {
                time_ms: 10,
                lane: 0,
            },
            ChartEvent::Note {
                time_ms: 10,
                lane: 0,
            },
        ]);
        assert!(duplicate.validate().is_err());
        let boundary = chart(vec![
            ChartEvent::Hold {
                start_ms: 10,
                end_ms: 30,
                lane: 0,
            },
            ChartEvent::Note {
                time_ms: 30,
                lane: 0,
            },
        ]);
        assert!(boundary.validate().is_ok());
    }
}
