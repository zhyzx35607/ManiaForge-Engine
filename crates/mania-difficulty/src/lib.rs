//! Explainable, deterministic mania difficulty estimates. Ratings and the
//! performance model are local heuristics and make no claim of official compatibility.
use mania_parser::{Chart, HitObject};
use mania_timing::TimingMap;
use serde::Serialize;

mod engine;
mod events;
pub use engine::{
    analyze_events, AggregateDifficulty, DifficultyReport, EngineConfig, EventStrain,
    SectionReport, SkillRating, SkillWeights,
};
pub use events::{ChartEvent, EventChart, MAX_CHART_EVENTS};

/// Explicit parser adapter; the engine itself only accepts validated note events.
pub fn events_from_chart(chart: &Chart) -> Result<EventChart, String> {
    EventChart::from_chart(chart)
}

#[derive(Clone, Debug)]
pub struct DifficultyConfig {
    pub section_ms: i64,
    pub decay_ms: f64,
    /// Density, chord load, and jack/repetition weights (kept compatible with v1 callers).
    pub skill_weights: [f64; 3],
    pub hand_movement_weight: f64,
    pub hold_weight: f64,
    /// Relative weight of lane movement between consecutive event groups.
    pub transition_weight: f64,
    pub normalization: f64,
}
impl Default for DifficultyConfig {
    fn default() -> Self {
        Self {
            section_ms: 400,
            decay_ms: 1000.0,
            skill_weights: [1.0; 3],
            hand_movement_weight: 1.0,
            hold_weight: 1.0,
            transition_weight: 1.0,
            normalization: 1.0,
        }
    }
}
impl DifficultyConfig {
    pub fn validate(&self) -> Result<(), String> {
        if self.section_ms <= 0
            || !self.decay_ms.is_finite()
            || self.decay_ms <= 0.0
            || !self.normalization.is_finite()
            || self.normalization <= 0.0
            || !self.hand_movement_weight.is_finite()
            || self.hand_movement_weight < 0.0
            || self.hand_movement_weight > 1_000_000.0
            || !self.hold_weight.is_finite()
            || self.hold_weight < 0.0
            || self.hold_weight > 1_000_000.0
            || !self.transition_weight.is_finite()
            || self.transition_weight < 0.0
            || self.transition_weight > 1_000_000.0
            || self
                .skill_weights
                .iter()
                .any(|w| !w.is_finite() || *w < 0.0 || *w > 1_000_000.0)
            || !self.skill_weights.iter().sum::<f64>().is_finite()
            || self.skill_weights.iter().sum::<f64>() + self.hand_movement_weight + self.hold_weight
                == 0.0
        {
            return Err("section and decay times and normalization must be positive; skill weights must be finite, nonnegative, and not all zero".into());
        }
        Ok(())
    }
}

#[derive(Clone, Debug, Serialize)]
pub struct DifficultyResult {
    pub schema_version: u32,
    pub algorithm: &'static str,
    pub pp_model: &'static str,
    pub object_count: usize,
    pub star_rating: f64,
    pub performance_points: f64,
    pub skills: SkillComponents,
    pub lane_strain: Vec<f64>,
    pub contributing_events: Vec<ObjectContribution>,
    pub sections: Vec<SectionAttribution>,
    pub peak_sections: Vec<PeakSection>,
    pub transition_peak: f64,
    pub diagnostics: Vec<String>,
}
#[derive(Clone, Debug, Serialize)]
pub struct PeakSection {
    pub skill: &'static str,
    pub start_time: i64,
    pub rating: f64,
    pub note_indices: Vec<usize>,
}
#[derive(Clone, Debug, Serialize)]
pub struct SkillComponents {
    pub density: f64,
    pub chord: f64,
    pub hand_movement: f64,
    pub jack: f64,
    pub hold: f64,
}
#[derive(Clone, Debug, Serialize)]
pub struct SectionAttribution {
    pub start_time: i64,
    pub object_count: usize,
    pub density: f64,
    pub chord: f64,
    pub hand_movement: f64,
    pub jack: f64,
    pub hold: f64,
    pub transition: f64,
    pub dominant_skill: &'static str,
    pub note_indices: Vec<usize>,
}
#[derive(Clone, Debug, Serialize)]
pub struct ObjectContribution {
    pub index: usize,
    pub time: i64,
    pub lane: u8,
    pub density: f64,
    pub chord: f64,
    pub hand_movement: f64,
    pub jack: f64,
    pub hold: f64,
    pub transition: f64,
}
#[derive(Clone, Debug, Serialize)]
pub struct Analysis {
    pub schema_version: u32,
    pub algorithm: &'static str,
    pub objects: usize,
    pub star_rating: f64,
    pub skills: SkillComponents,
    pub column_strain: Vec<f64>,
    pub contributions: Vec<ObjectContribution>,
    pub sections: Vec<SectionAttribution>,
    pub timing_segments: usize,
}

/// Analyze chart and tempo map together. Timing maps must have a valid tempo segment;
/// chart timestamps remain the canonical event times while tempo context scales density.
pub fn analyze_with_timing(
    chart: &Chart,
    timing: &TimingMap,
    config: &DifficultyConfig,
) -> Result<Analysis, String> {
    let segments = timing.segments();
    if segments.is_empty() {
        return Err("timing map must contain at least one tempo segment".into());
    }
    analyze_internal(chart, config, Some(segments))
}

fn analyze_internal(
    chart: &Chart,
    config: &DifficultyConfig,
    timing: Option<&[mania_timing::Segment]>,
) -> Result<Analysis, String> {
    config.validate()?;
    validate_chart(chart)?;
    let lanes = usize::from(chart.keys);
    let mut ordered: Vec<(usize, &HitObject)> = chart.hit_objects.iter().enumerate().collect();
    ordered.sort_by_key(|(index, object)| (object.time, *index));
    let mut lane_last = vec![None::<i64>; lanes];
    let mut lane_state = vec![0.0; lanes];
    let mut contributions: Vec<ObjectContribution> = Vec::with_capacity(ordered.len());
    let mut sections = Vec::new();
    let mut at = 0;
    let mut previous_lane = None;
    while at < ordered.len() {
        let start = ordered[at].1.time / config.section_ms * config.section_ms;
        let stop = start.saturating_add(config.section_ms);
        let mut section = SectionAttribution {
            start_time: start,
            object_count: 0,
            density: 0.0,
            chord: 0.0,
            hand_movement: 0.0,
            jack: 0.0,
            hold: 0.0,
            transition: 0.0,
            dominant_skill: "density",
            note_indices: Vec::new(),
        };
        while at < ordered.len() && (ordered[at].1.time < stop || stop == i64::MAX) {
            let time = ordered[at].1.time;
            let mut end = at + 1;
            while end < ordered.len() && ordered[end].1.time == time {
                end += 1;
            }
            let chord_size = end - at;
            let lane_center = ordered[at..end]
                .iter()
                .map(|(_, object)| f64::from(object.column))
                .sum::<f64>()
                / chord_size as f64;
            let movement = previous_lane.map_or(0.0, |previous: f64| {
                (lane_center - previous).abs() / (lanes.saturating_sub(1).max(1) as f64)
                    * config.transition_weight
            });
            let tempo_factor = timing.map_or(1.0, |segments| {
                let segment = segments
                    .iter()
                    .rev()
                    .find(|segment| segment.start_time_ms <= time as f64)
                    .unwrap_or(&segments[0]);
                (500.0 / segment.beat_length_ms).sqrt()
            });
            for &(index, object) in &ordered[at..end] {
                let lane = usize::from(object.column);
                let gap = lane_last[lane].map_or(config.decay_ms, |last| {
                    time.saturating_sub(last).max(1) as f64
                });
                let raw_density = (1000.0 / gap).min(20.0) * tempo_factor;
                lane_state[lane] = lane_state[lane] * (-gap / config.decay_ms).exp() + raw_density;
                let jack = if lane_last[lane].is_some() {
                    raw_density.sqrt()
                } else {
                    0.0
                };
                let chord = chord_size.saturating_sub(1) as f64 / lanes as f64;
                let transition = movement / chord_size as f64;
                let hold = if object.is_hold {
                    ((object.end_time - time) as f64 / config.decay_ms).min(2.0)
                } else {
                    0.0
                };
                section.density += lane_state[lane];
                section.jack += jack;
                section.chord += chord;
                section.hand_movement += transition;
                section.hold += hold;
                section.transition += transition;
                section.note_indices.push(index);
                contributions.push(ObjectContribution {
                    index,
                    time,
                    lane: object.column,
                    density: lane_state[lane],
                    chord,
                    hand_movement: transition,
                    jack,
                    hold,
                    transition,
                });
                lane_last[lane] = Some(time);
            }
            previous_lane = Some(lane_center);
            section.object_count += chord_size;
            at = end;
        }
        let norm = (section.object_count.max(1) as f64).sqrt();
        section.density /= norm;
        section.chord /= norm;
        section.jack /= norm;
        section.hand_movement /= norm;
        section.hold /= norm;
        section.transition /= norm;
        let candidates = [
            (section.density, "density"),
            (section.chord, "chord"),
            (section.hand_movement, "hand_movement"),
            (section.jack, "jack"),
            (section.hold, "hold"),
        ];
        section.dominant_skill = candidates
            .into_iter()
            .max_by(|a, b| a.0.total_cmp(&b.0))
            .map_or("density", |candidate| candidate.1);
        sections.push(section);
    }
    let peaks = [0, 1, 2, 3, 4].map(|skill| {
        sections
            .iter()
            .map(|section| match skill {
                0 => section.density,
                1 => section.chord,
                2 => section.hand_movement,
                3 => section.jack,
                _ => section.hold,
            })
            .fold(0.0_f64, f64::max)
    });
    let weights = [
        config.skill_weights[0],
        config.skill_weights[1],
        config.hand_movement_weight,
        config.skill_weights[2],
        config.hold_weight,
    ];
    let values = std::array::from_fn::<_, 5, _>(|index| {
        peaks[index] * weights[index] / config.normalization
    });
    let star_rating = values.iter().map(|value| value * value).sum::<f64>().sqrt();
    Ok(Analysis {
        schema_version: 1,
        algorithm: "maniaforge-lane-strain-v1",
        objects: ordered.len(),
        star_rating,
        skills: SkillComponents {
            density: values[0],
            chord: values[1],
            hand_movement: values[2],
            jack: values[3],
            hold: values[4],
        },
        column_strain: lane_state,
        contributions,
        sections,
        timing_segments: timing.map_or(0, <[_]>::len),
    })
}

#[derive(Clone, Debug)]
pub struct PerformanceConfig {
    pub miss_penalty: f64,
    pub combo_penalty: f64,
}
impl Default for PerformanceConfig {
    fn default() -> Self {
        Self {
            miss_penalty: 0.02,
            combo_penalty: 0.10,
        }
    }
}
#[derive(Clone, Debug)]
pub struct ReplayStats {
    pub judged: usize,
    pub misses: usize,
    pub max_combo: Option<usize>,
    pub accuracy: Option<f64>,
}
#[derive(Clone, Debug, Serialize)]
pub struct PerformanceRating {
    pub model: &'static str,
    pub rating: Option<f64>,
    pub valid: bool,
    pub reason: Option<String>,
}

/// Local replay scoring model. Its output is not official game PP.
pub fn performance_rating(
    difficulty: &Analysis,
    replay: &ReplayStats,
    config: &PerformanceConfig,
) -> PerformanceRating {
    let invalid = |reason: &str| PerformanceRating {
        model: "maniaforge-local-pp-v1",
        rating: None,
        valid: false,
        reason: Some(reason.into()),
    };
    if !config.miss_penalty.is_finite()
        || config.miss_penalty < 0.0
        || !config.combo_penalty.is_finite()
        || config.combo_penalty < 0.0
    {
        return invalid("invalid penalty configuration");
    }
    let Some(accuracy) = replay.accuracy else {
        return invalid("accuracy is incomplete");
    };
    let Some(combo) = replay.max_combo else {
        return invalid("maximum combo is incomplete");
    };
    if replay.judged == 0
        || replay.misses > replay.judged
        || combo > replay.judged
        || !accuracy.is_finite()
        || !(0.0..=1.0).contains(&accuracy)
        || !difficulty.star_rating.is_finite()
        || difficulty.star_rating < 0.0
    {
        return invalid("replay or difficulty statistics are invalid");
    }
    let miss_factor = (1.0 - config.miss_penalty)
        .max(0.0)
        .powf(replay.misses as f64);
    let combo_ratio = combo as f64 / replay.judged as f64;
    PerformanceRating {
        model: "maniaforge-local-pp-v1",
        rating: Some(
            difficulty.star_rating.powf(2.0)
                * accuracy.powf(5.0)
                * miss_factor
                * (1.0 - config.combo_penalty * (1.0 - combo_ratio)).max(0.0),
        ),
        valid: true,
        reason: None,
    }
}

/// Analyze stable `(time, original index)` note order. Section peaks aggregate
/// exponentially decayed lane states; each section retains original note indices.
pub fn analyze(chart: &Chart, config: &DifficultyConfig) -> Result<Analysis, String> {
    analyze_internal(chart, config, None)
}

fn validate_chart(chart: &Chart) -> Result<(), String> {
    if !(1..=18).contains(&chart.keys)
        || chart.hit_objects.len() > MAX_CHART_EVENTS
        || chart.hit_objects.iter().any(|object| {
            object.time < 0
                || object.end_time < object.time
                || object.column >= chart.keys
                || (object.is_hold && object.end_time == object.time)
        })
    {
        return Err("chart has invalid key count, time, hold duration, or lane".into());
    }
    Ok(())
}

pub fn estimate(chart: &Chart, config: &DifficultyConfig) -> Result<DifficultyResult, String> {
    let analysis = analyze(chart, config)?;
    Ok(result_from_analysis(analysis, config))
}

pub fn estimate_with_timing(
    chart: &Chart,
    timing: &TimingMap,
    config: &DifficultyConfig,
) -> Result<DifficultyResult, String> {
    Ok(result_from_analysis(
        analyze_with_timing(chart, timing, config)?,
        config,
    ))
}

fn result_from_analysis(analysis: Analysis, config: &DifficultyConfig) -> DifficultyResult {
    // Transparent local heuristic; no proprietary calibration or compatibility claim.
    let performance_points =
        analysis.star_rating.powf(2.0) * (1.0 + analysis.objects as f64 / 1500.0).ln_1p();
    let mut diagnostics = Vec::new();
    if analysis.objects == 0 {
        diagnostics.push("empty_chart".into());
    }
    if analysis.objects < 16 {
        diagnostics.push("sparse_chart_estimate".into());
    }
    let transition_peak = analysis
        .sections
        .iter()
        .map(|section| section.transition)
        .fold(0.0_f64, f64::max);
    let skills = [
        ("density", analysis.skills.density, 0),
        ("chord", analysis.skills.chord, 1),
        ("hand_movement", analysis.skills.hand_movement, 2),
        ("jack", analysis.skills.jack, 3),
        ("hold", analysis.skills.hold, 4),
    ];
    let peak_sections = skills
        .into_iter()
        .filter_map(|(skill, rating, component_index)| {
            analysis
                .sections
                .iter()
                .filter(|section| section.object_count > 0)
                .max_by(|a, b| section_skill(a, skill).total_cmp(&section_skill(b, skill)))
                .map(|section| PeakSection {
                    skill,
                    start_time: section.start_time,
                    rating: section_skill(section, skill)
                        * [
                            config.skill_weights[0],
                            config.skill_weights[1],
                            config.hand_movement_weight,
                            config.skill_weights[2],
                            config.hold_weight,
                        ][component_index]
                        / config.normalization,
                    note_indices: section.note_indices.clone(),
                })
                .filter(|_| rating > 0.0)
        })
        .collect();
    DifficultyResult {
        schema_version: 1,
        algorithm: analysis.algorithm,
        pp_model: "maniaforge-local-pp-v1",
        object_count: analysis.objects,
        star_rating: analysis.star_rating,
        performance_points,
        skills: analysis.skills,
        lane_strain: analysis.column_strain,
        contributing_events: analysis.contributions,
        sections: analysis.sections,
        peak_sections,
        transition_peak,
        diagnostics,
    }
}

fn section_skill(section: &SectionAttribution, skill: &str) -> f64 {
    match skill {
        "density" => section.density,
        "chord" => section.chord,
        "hand_movement" => section.hand_movement,
        "jack" => section.jack,
        "hold" => section.hold,
        _ => 0.0,
    }
}

// Compatibility API retained for existing consumers.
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
    let result = estimate(chart, &DifficultyConfig::default()).expect("default config is valid");
    Difficulty {
        star_rating: result.star_rating,
        pp: result.performance_points,
        jack: result.skills.jack,
        chordjack: result.skills.chord,
        stream: result.skills.density,
        jumpstream: result.skills.chord,
        handstream: result.skills.chord,
        tech: result.skills.jack,
        ln: 0.0,
        column_strain: result.lane_strain,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn chart(step: i64) -> Chart {
        let mut chart = Chart {
            keys: 4,
            ..Chart::default()
        };
        for i in 0..24 {
            chart.hit_objects.push(HitObject {
                time: i * step,
                end_time: i * step,
                column: (i % 4) as u8,
                is_hold: false,
            });
        }
        chart
    }
    #[test]
    fn attribution_is_stable_and_density_is_monotonic() {
        let cfg = DifficultyConfig::default();
        let fast = estimate(&chart(80), &cfg).unwrap();
        assert!(fast.star_rating > estimate(&chart(160), &cfg).unwrap().star_rating);
        assert_eq!(
            fast.sections
                .iter()
                .map(|s| s.note_indices.len())
                .sum::<usize>(),
            24
        );
        assert_eq!(
            serde_json::to_string(&fast).unwrap(),
            serde_json::to_string(&estimate(&chart(80), &cfg).unwrap()).unwrap()
        );
    }
    #[test]
    fn empty_and_malformed_chart_behavior_is_explicit() {
        let empty = estimate(
            &Chart {
                keys: 4,
                ..Chart::default()
            },
            &DifficultyConfig::default(),
        )
        .unwrap();
        assert_eq!(empty.star_rating, 0.0);
        assert!(empty.diagnostics.contains(&"empty_chart".into()));
        let mut bad = Chart {
            keys: 4,
            ..Chart::default()
        };
        bad.hit_objects.push(HitObject {
            time: 1,
            end_time: 1,
            column: 4,
            is_hold: false,
        });
        assert!(estimate(&bad, &DifficultyConfig::default()).is_err());
    }

    #[test]
    fn parser_adapter_preserves_holds_and_rejects_malformed_taps() {
        let chart = Chart {
            keys: 4,
            hit_objects: vec![HitObject {
                time: 10,
                end_time: 30,
                column: 2,
                is_hold: true,
            }],
            ..Chart::default()
        };
        assert_eq!(
            events_from_chart(&chart).unwrap().events,
            vec![ChartEvent::Hold {
                start_ms: 10,
                end_ms: 30,
                lane: 2
            }]
        );
        let malformed = Chart {
            hit_objects: vec![HitObject {
                time: 10,
                end_time: 20,
                column: 0,
                is_hold: false,
            }],
            ..chart
        };
        assert!(events_from_chart(&malformed).is_err());
    }

    #[test]
    fn timing_and_patterns_are_explainable_and_ordered() {
        let cfg = DifficultyConfig::default();
        let alternating = chart(160);
        let mut jacks = alternating.clone();
        for (index, object) in jacks.hit_objects.iter_mut().enumerate() {
            object.column = if index % 4 < 2 { 0 } else { 1 };
        }
        let timing = TimingMap::build(&[
            mania_timing::TimingPoint::Tempo {
                time_ms: 0.0,
                beat_length_ms: 500.0,
            },
            mania_timing::TimingPoint::Tempo {
                time_ms: 1200.0,
                beat_length_ms: 250.0,
            },
        ])
        .unwrap();
        let timed = analyze_with_timing(&alternating, &timing, &cfg).unwrap();
        assert_eq!(timed.timing_segments, 2);
        assert!(timed.contributions.iter().any(|item| item.transition > 0.0));
        assert!(timed
            .sections
            .iter()
            .any(|section| section.transition > 0.0));
        let alternating_jack = analyze(&alternating, &cfg).unwrap().skills.jack;
        let jack_skill = analyze(&jacks, &cfg).unwrap().skills.jack;
        assert!(jack_skill > alternating_jack);
        assert!(timed.star_rating.is_finite());
    }

    #[test]
    fn holds_chords_and_hand_movement_have_separate_attributions() {
        let mut taps = chart(160);
        let baseline = analyze(&taps, &DifficultyConfig::default()).unwrap();
        let movement = baseline.skills.hand_movement;
        for object in &mut taps.hit_objects {
            object.is_hold = true;
            object.end_time = object.time + 500;
        }
        let held = analyze(&taps, &DifficultyConfig::default()).unwrap();
        assert!(held.skills.hold > 0.0);
        assert_eq!(held.skills.hand_movement, movement);
        assert!(held.contributions.iter().all(|event| event.hold > 0.0));

        let mut chords = chart(160);
        for object in &mut chords.hit_objects {
            object.column %= 2;
        }
        for object in &chords.hit_objects.clone() {
            let mut second = object.clone();
            second.column += 2;
            chords.hit_objects.push(second);
        }
        assert!(
            analyze(&chords, &DifficultyConfig::default())
                .unwrap()
                .skills
                .chord
                > 0.0
        );
        assert_eq!(baseline.skills.hold, 0.0);
    }

    #[test]
    fn event_api_covers_empty_dense_mixed_and_boundary_timing_inputs() {
        let config = EngineConfig::default();
        let empty = EventChart {
            lanes: 4,
            events: vec![],
        };
        let empty_result = analyze_events(&empty, &config).unwrap();
        assert_eq!(empty_result.star_rating, 0.0);
        assert!(empty_result.sections.is_empty());

        let mut events = Vec::new();
        for index in 0..128_i64 {
            let time_ms = index * 8;
            let lane = (index % 4) as u8;
            if index % 8 == 0 {
                events.push(ChartEvent::Hold {
                    start_ms: time_ms,
                    end_ms: time_ms + 4,
                    lane,
                });
            } else {
                events.push(ChartEvent::Note { time_ms, lane });
            }
        }
        events.push(ChartEvent::Note {
            time_ms: 8,
            lane: 2,
        });
        let dense = EventChart { lanes: 4, events };
        let result = analyze_events(&dense, &config).unwrap();
        assert_eq!(result.event_count, 129);
        assert!(result.skills.jack > 0.0);
        assert!(result.sections.iter().any(|section| section.chord > 0.0));
        assert!(result.star_rating.is_finite());
        assert_eq!(
            serde_json::to_vec(&result).unwrap(),
            serde_json::to_vec(&analyze_events(&dense, &config).unwrap()).unwrap()
        );

        let boundary = EventChart {
            lanes: 1,
            events: vec![
                ChartEvent::Note {
                    time_ms: 0,
                    lane: 0,
                },
                ChartEvent::Note {
                    time_ms: i64::MAX,
                    lane: 0,
                },
            ],
        };
        assert!(analyze_events(&boundary, &config).is_ok());
    }

    #[test]
    fn rejects_oversized_and_malformed_event_charts() {
        let oversized = EventChart {
            lanes: 1,
            events: vec![
                ChartEvent::Note {
                    time_ms: 0,
                    lane: 0
                };
                MAX_CHART_EVENTS + 1
            ],
        };
        assert!(oversized.validate().is_err());
        let malformed = EventChart {
            lanes: 2,
            events: vec![ChartEvent::Hold {
                start_ms: 5,
                end_ms: 5,
                lane: 1,
            }],
        };
        assert!(analyze_events(&malformed, &EngineConfig::default()).is_err());
    }
}
