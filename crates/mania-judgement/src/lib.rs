//! Deterministic event-to-judgement simulation, independent of difficulty rating.
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Judgement {
    Marvelous,
    Perfect,
    Great,
    Good,
    Ok,
    Miss,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct TimingWindows {
    pub marvelous_ms: i64,
    pub perfect_ms: i64,
    pub great_ms: i64,
    pub good_ms: i64,
    pub ok_ms: i64,
}

impl TimingWindows {
    pub fn validate(&self) -> Result<(), String> {
        let values = [
            self.marvelous_ms,
            self.perfect_ms,
            self.great_ms,
            self.good_ms,
            self.ok_ms,
        ];
        if values.iter().any(|value| *value < 0) || values.windows(2).any(|pair| pair[0] > pair[1])
        {
            return Err("timing windows must be nonnegative and monotonically increasing".into());
        }
        Ok(())
    }
    fn classify(&self, delta: i64) -> Judgement {
        let error = delta.saturating_abs();
        if error <= self.marvelous_ms {
            Judgement::Marvelous
        } else if error <= self.perfect_ms {
            Judgement::Perfect
        } else if error <= self.great_ms {
            Judgement::Great
        } else if error <= self.good_ms {
            Judgement::Good
        } else if error <= self.ok_ms {
            Judgement::Ok
        } else {
            Judgement::Miss
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct Ruleset {
    pub id: String,
    pub windows: TimingWindows,
    pub hold_breaks_on_release: bool,
}
impl Ruleset {
    pub fn validate(&self) -> Result<(), String> {
        if self.id.trim().is_empty() {
            return Err("ruleset id must not be empty".into());
        }
        self.windows.validate()
    }
    pub fn standard() -> Self {
        Self {
            id: "standard-v1".into(),
            windows: TimingWindows {
                marvelous_ms: 10,
                perfect_ms: 22,
                great_ms: 45,
                good_ms: 90,
                ok_ms: 135,
            },
            hold_breaks_on_release: true,
        }
    }
}
impl Default for Ruleset {
    fn default() -> Self {
        Self::standard()
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum InputKind {
    Press,
    Release,
}
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct InputEvent {
    pub time_ms: i64,
    pub lane: u8,
    pub kind: InputKind,
}
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct Note {
    pub id: u32,
    pub lane: u8,
    pub start_ms: i64,
    pub end_ms: Option<i64>,
}
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct TimingPoint {
    pub time_ms: i64,
    pub windows: TimingWindows,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct SimulationInput {
    pub schema_version: u32,
    pub lanes: u8,
    pub ruleset: Ruleset,
    pub notes: Vec<Note>,
    #[serde(default)]
    pub timing_points: Vec<TimingPoint>,
    pub events: Vec<InputEvent>,
}
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct NoteResult {
    pub note_id: u32,
    pub judgement: Judgement,
    pub error_ms: Option<i64>,
    pub hold_completed: Option<bool>,
}
#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub struct Counts {
    pub marvelous: u32,
    pub perfect: u32,
    pub great: u32,
    pub good: u32,
    pub ok: u32,
    pub miss: u32,
}
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct Statistics {
    pub score: u64,
    pub combo: u32,
    pub max_combo: u32,
    pub counts: Counts,
}
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct SimulationResult {
    pub schema_version: u32,
    pub ruleset_id: String,
    pub note_results: Vec<NoteResult>,
    pub statistics: Statistics,
}

pub fn simulate(input: &SimulationInput) -> Result<SimulationResult, String> {
    if input.schema_version != 1 {
        return Err("input schema_version must be 1".into());
    }
    if !(1..=18).contains(&input.lanes) {
        return Err("lanes must be between 1 and 18".into());
    }
    input.ruleset.validate()?;
    let mut ids = std::collections::BTreeSet::new();
    for note in &input.notes {
        if note.lane >= input.lanes
            || note.end_ms.is_some_and(|end| end < note.start_ms)
            || !ids.insert(note.id)
        {
            return Err(format!("invalid or duplicate note {}", note.id));
        }
    }
    for point in &input.timing_points {
        point.windows.validate()?;
    }
    let mut events = input.events.clone();
    for (index, event) in events.iter().enumerate() {
        if event.lane >= input.lanes {
            return Err(format!("event {index} has invalid lane"));
        }
    }
    // Stable sorting defines equal-time precedence as original input order.
    events.sort_by_key(|event| event.time_ms);
    let mut notes = input.notes.clone();
    notes.sort_by_key(|note| (note.start_ms, note.lane, note.id));
    let mut down = vec![false; usize::from(input.lanes)];
    let mut assigned = vec![false; notes.len()];
    let mut results = Vec::new();
    let mut active_holds: BTreeMap<u8, (usize, i64)> = BTreeMap::new();
    let mut points = input.timing_points.clone();
    points.sort_by_key(|point| point.time_ms);
    let mut point_index = 0;
    for event in events {
        while point_index < points.len() && points[point_index].time_ms <= event.time_ms {
            point_index += 1;
        }
        let windows = if point_index == 0 {
            &input.ruleset.windows
        } else {
            &points[point_index - 1].windows
        };
        let lane = usize::from(event.lane);
        match event.kind {
            InputKind::Press if down[lane] => continue,
            InputKind::Press => {
                down[lane] = true;
                if let Some((note_index, _)) = active_holds.get(&event.lane).copied() {
                    let _ = note_index;
                }
                if let Some(note_index) = notes.iter().enumerate().find_map(|(i, note)| {
                    (!assigned[i]
                        && note.lane == event.lane
                        && note.start_ms.saturating_sub(event.time_ms).saturating_abs()
                            <= windows.ok_ms)
                        .then_some(i)
                }) {
                    assigned[note_index] = true;
                    let note = &notes[note_index];
                    let error = event.time_ms.saturating_sub(note.start_ms);
                    let judgement = windows.classify(error);
                    let hold = note.end_ms.map(|end| {
                        active_holds.insert(event.lane, (note_index, end));
                        (false, judgement, error)
                    });
                    results.push(NoteResult {
                        note_id: note.id,
                        judgement,
                        error_ms: Some(error),
                        hold_completed: hold.map(|_| false),
                    });
                }
            }
            InputKind::Release => {
                if !down[lane] {
                    continue;
                }
                down[lane] = false;
                if let Some((note_index, end_ms)) = active_holds.remove(&event.lane) {
                    let note = &notes[note_index];
                    let complete = !input.ruleset.hold_breaks_on_release || event.time_ms >= end_ms;
                    if let Some(result) =
                        results.iter_mut().find(|result| result.note_id == note.id)
                    {
                        result.hold_completed = Some(complete);
                        if !complete {
                            result.judgement = Judgement::Miss;
                        }
                    }
                }
            }
        }
    }
    for (index, note) in notes.iter().enumerate() {
        if !assigned[index] {
            results.push(NoteResult {
                note_id: note.id,
                judgement: Judgement::Miss,
                error_ms: None,
                hold_completed: note.end_ms.map(|_| false),
            });
        } else if active_holds.values().any(|(active, _)| *active == index) {
            if let Some(result) = results.iter_mut().find(|result| result.note_id == note.id) {
                result.hold_completed = Some(false);
                result.judgement = Judgement::Miss;
            }
        }
    }
    results.sort_by_key(|result| result.note_id);
    let mut stats = Statistics {
        score: 0,
        combo: 0,
        max_combo: 0,
        counts: Counts::default(),
    };
    for result in &results {
        let (count, points) = match result.judgement {
            Judgement::Marvelous => (&mut stats.counts.marvelous, 1000),
            Judgement::Perfect => (&mut stats.counts.perfect, 900),
            Judgement::Great => (&mut stats.counts.great, 600),
            Judgement::Good => (&mut stats.counts.good, 300),
            Judgement::Ok => (&mut stats.counts.ok, 100),
            Judgement::Miss => (&mut stats.counts.miss, 0),
        };
        *count += 1;
        stats.score += points;
        if result.judgement == Judgement::Miss {
            stats.combo = 0;
        } else {
            stats.combo += 1;
            stats.max_combo = stats.max_combo.max(stats.combo);
        }
    }
    Ok(SimulationResult {
        schema_version: 1,
        ruleset_id: input.ruleset.id.clone(),
        note_results: results,
        statistics: stats,
    })
}

/// Runs judgments with the saved input timing offset applied to input events.
/// A positive value means the measured key event was late, so judgment treats it as earlier.
/// Chart note times and timing points remain unchanged.
pub fn simulate_with_offset(
    input: &SimulationInput,
    timing_offset_ms: f64,
) -> Result<SimulationResult, String> {
    if !timing_offset_ms.is_finite() {
        return Err("timing offset must be finite".into());
    }
    let shift_ms = timing_offset_ms.round() as i64;
    let mut adjusted = input.clone();
    for event in &mut adjusted.events {
        event.time_ms = event.time_ms.saturating_sub(shift_ms);
    }
    simulate(&adjusted)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn boundaries_hold_simultaneity_and_sort_order_are_deterministic() {
        let mut input = SimulationInput {
            schema_version: 1,
            lanes: 2,
            ruleset: Ruleset::standard(),
            notes: vec![
                Note {
                    id: 2,
                    lane: 1,
                    start_ms: 100,
                    end_ms: Some(200),
                },
                Note {
                    id: 1,
                    lane: 0,
                    start_ms: 100,
                    end_ms: None,
                },
            ],
            timing_points: vec![],
            events: vec![
                InputEvent {
                    time_ms: 210,
                    lane: 1,
                    kind: InputKind::Release,
                },
                InputEvent {
                    time_ms: 122,
                    lane: 0,
                    kind: InputKind::Press,
                },
                InputEvent {
                    time_ms: 100,
                    lane: 1,
                    kind: InputKind::Press,
                },
            ],
        };
        input.events.push(InputEvent {
            time_ms: 200,
            lane: 1,
            kind: InputKind::Release,
        });
        let result = simulate(&input).unwrap();
        assert_eq!(
            result
                .note_results
                .iter()
                .find(|r| r.note_id == 1)
                .unwrap()
                .judgement,
            Judgement::Perfect
        );
        assert_eq!(
            result
                .note_results
                .iter()
                .find(|r| r.note_id == 2)
                .unwrap()
                .hold_completed,
            Some(true)
        );
        assert_eq!(
            serde_json::to_string(&result).unwrap(),
            serde_json::to_string(&simulate(&input).unwrap()).unwrap()
        );
    }
    #[test]
    fn invalid_windows_are_rejected() {
        let mut rules = Ruleset::standard();
        rules.windows.good_ms = 1;
        assert!(rules.validate().is_err());
    }

    #[test]
    fn positive_late_and_negative_early_taps_are_compensated_without_moving_chart_times() {
        for (tap_error_ms, setting_ms) in [(38, 38.0), (-38, -38.0)] {
            let input = SimulationInput {
                schema_version: 1,
                lanes: 1,
                ruleset: Ruleset::standard(),
                notes: vec![Note {
                    id: 1,
                    lane: 0,
                    start_ms: 1000,
                    end_ms: None,
                }],
                timing_points: vec![TimingPoint {
                    time_ms: 900,
                    windows: TimingWindows {
                        marvelous_ms: 10,
                        perfect_ms: 22,
                        great_ms: 45,
                        good_ms: 90,
                        ok_ms: 135,
                    },
                }],
                events: vec![InputEvent {
                    time_ms: 1000 + tap_error_ms,
                    lane: 0,
                    kind: InputKind::Press,
                }],
            };
            let original_notes = input.notes.clone();
            let original_timing_points = input.timing_points.clone();
            let unadjusted = simulate(&input).unwrap();
            let adjusted = simulate_with_offset(&input, setting_ms).unwrap();
            assert_eq!(unadjusted.note_results[0].error_ms, Some(tap_error_ms));
            assert_eq!(adjusted.note_results[0].error_ms, Some(0));
            assert_eq!(adjusted.note_results[0].judgement, Judgement::Marvelous);
            assert_eq!(input.notes, original_notes);
            assert_eq!(input.timing_points, original_timing_points);
        }
    }
}
