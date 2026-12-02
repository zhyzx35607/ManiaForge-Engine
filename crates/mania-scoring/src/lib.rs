//! Deterministic, versioned scoring for lane-based rhythm charts.
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

pub const INPUT_SCHEMA_VERSION: u32 = 1;
pub const MAX_OBJECTS: usize = 1_000_000;
pub const MAX_EVENTS: usize = 2_000_000;

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct Chart {
    pub schema_version: u32,
    pub lanes: u8,
    pub objects: Vec<ChartObject>,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct ChartObject {
    pub id: u32,
    pub lane: u8,
    pub start_ms: i64,
    #[serde(default)]
    pub end_ms: Option<i64>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EventKind {
    Press,
    Release,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct KeyEvent {
    pub time_ms: i64,
    pub lane: u8,
    pub kind: EventKind,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct JudgmentWindows {
    pub marvelous_ms: i64,
    pub perfect_ms: i64,
    pub great_ms: i64,
    pub good_ms: i64,
    pub ok_ms: i64,
}

impl JudgmentWindows {
    fn validate(&self) -> Result<(), String> {
        let windows = [
            self.marvelous_ms,
            self.perfect_ms,
            self.great_ms,
            self.good_ms,
            self.ok_ms,
        ];
        if windows.iter().any(|window| *window < 0)
            || windows.windows(2).any(|pair| pair[0] > pair[1])
        {
            return Err("judgment windows must be nonnegative and ordered".into());
        }
        Ok(())
    }
    fn classify(&self, error_ms: i64) -> Judgment {
        let error = error_ms.unsigned_abs();
        if error <= self.marvelous_ms as u64 {
            Judgment::Marvelous
        } else if error <= self.perfect_ms as u64 {
            Judgment::Perfect
        } else if error <= self.great_ms as u64 {
            Judgment::Great
        } else if error <= self.good_ms as u64 {
            Judgment::Good
        } else if error <= self.ok_ms as u64 {
            Judgment::Ok
        } else {
            Judgment::Miss
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct JudgmentWeights {
    pub marvelous: u64,
    pub perfect: u64,
    pub great: u64,
    pub good: u64,
    pub ok: u64,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct ScoringRules {
    pub schema_version: u32,
    pub id: String,
    pub windows: JudgmentWindows,
    pub weights: JudgmentWeights,
    pub miss_weight: u64,
    /// A hold is a miss if released before its endpoint or left held at chart end.
    pub hold_breaks_on_release: bool,
}

impl ScoringRules {
    pub fn standard() -> Self {
        Self {
            schema_version: 1,
            id: "maniaforge-standard-v1".into(),
            windows: JudgmentWindows {
                marvelous_ms: 10,
                perfect_ms: 22,
                great_ms: 45,
                good_ms: 90,
                ok_ms: 135,
            },
            weights: JudgmentWeights {
                marvelous: 1000,
                perfect: 900,
                great: 600,
                good: 300,
                ok: 100,
            },
            miss_weight: 0,
            hold_breaks_on_release: true,
        }
    }
    pub fn validate(&self) -> Result<(), String> {
        if self.schema_version != 1 {
            return Err("unsupported scoring rules schema_version".into());
        }
        if self.id.trim().is_empty() {
            return Err("scoring rules id must not be empty".into());
        }
        self.windows.validate()?;
        if [
            self.weights.marvelous,
            self.weights.perfect,
            self.weights.great,
            self.weights.good,
            self.weights.ok,
        ]
        .contains(&0)
        {
            return Err("judgment weights must be positive".into());
        }
        if self.miss_weight > self.weights.ok {
            return Err("miss weight must not exceed OK weight".into());
        }
        Ok(())
    }
}
impl Default for ScoringRules {
    fn default() -> Self {
        Self::standard()
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Judgment {
    Marvelous,
    Perfect,
    Great,
    Good,
    Ok,
    Miss,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct ObjectJudgment {
    pub object_id: u32,
    pub lane: u8,
    pub judgment: Judgment,
    pub error_ms: Option<i64>,
    pub hold_completed: Option<bool>,
    pub combo: u32,
    pub score: u64,
}

#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub struct JudgmentCounts {
    pub marvelous: u32,
    pub perfect: u32,
    pub great: u32,
    pub good: u32,
    pub ok: u32,
    pub miss: u32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DeviationSummary {
    pub sample_count: usize,
    pub mean_signed_error_ms: Option<f64>,
    pub mean_absolute_error_ms: Option<f64>,
    pub standard_deviation_ms: Option<f64>,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct Diagnostic {
    pub event_index: usize,
    pub code: String,
    pub message: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SimulationResult {
    pub schema_version: u32,
    pub rules_id: String,
    pub total_score: u64,
    pub maximum_score: u64,
    pub accuracy: f64,
    pub counts: JudgmentCounts,
    pub max_combo: u32,
    pub ending_combo: u32,
    pub deviations: DeviationSummary,
    pub ledger: Vec<ObjectJudgment>,
    pub diagnostics: Vec<Diagnostic>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct SimulationInput {
    pub schema_version: u32,
    pub chart: Chart,
    pub events: Vec<KeyEvent>,
    pub rules: ScoringRules,
}

#[derive(Clone, Debug)]
struct MatchedObject {
    judgment: Judgment,
    error: Option<i64>,
    hold_completed: Option<bool>,
}

pub fn simulate(input: &SimulationInput) -> Result<SimulationResult, String> {
    validate(input)?;
    let mut objects = input.chart.objects.clone();
    objects.sort_by_key(|object| (object.start_ms, object.lane, object.id));
    let mut event_order: Vec<usize> = (0..input.events.len()).collect();
    event_order.sort_by_key(|index| (input.events[*index].time_ms, *index));
    let mut diagnostics = Vec::new();
    for (event_index, pair) in input.events.windows(2).enumerate() {
        if pair[1].time_ms < pair[0].time_ms {
            diagnostics.push(Diagnostic {
                event_index: event_index + 1,
                code: "out_of_order".into(),
                message: "event timestamp precedes an earlier input event".into(),
            });
        }
    }
    let mut held = vec![false; usize::from(input.chart.lanes)];
    let mut assigned = vec![None; objects.len()];
    let mut active_hold: Vec<Option<usize>> = vec![None; usize::from(input.chart.lanes)];
    let mut lane_objects: Vec<Vec<usize>> = vec![Vec::new(); usize::from(input.chart.lanes)];
    for (index, object) in objects.iter().enumerate() {
        lane_objects[usize::from(object.lane)].push(index);
    }
    let mut cursors = vec![0usize; usize::from(input.chart.lanes)];
    for event_index in event_order {
        let event = &input.events[event_index];
        let lane = usize::from(event.lane);
        match event.kind {
            EventKind::Press => {
                if held[lane] {
                    diagnostics.push(Diagnostic {
                        event_index,
                        code: "duplicate_press".into(),
                        message: "press ignored while lane is already held".into(),
                    });
                    continue;
                }
                held[lane] = true;
                let active = active_hold[lane];
                if let Some(hold_index) = active {
                    if event.time_ms >= objects[hold_index].end_ms.unwrap_or(i64::MAX) {
                        active_hold[lane] = None;
                    }
                }
                let list = &lane_objects[lane];
                let cursor = &mut cursors[lane];
                while *cursor < list.len() && assigned[list[*cursor]].is_some() {
                    *cursor += 1;
                }
                let candidate = list[*cursor..].iter().copied().find(|index| {
                    let object = &objects[*index];
                    event.time_ms.abs_diff(object.start_ms) <= input.rules.windows.ok_ms as u64
                });
                if let Some(index) = candidate {
                    let error = event.time_ms.saturating_sub(objects[index].start_ms);
                    let judgment = input.rules.windows.classify(error);
                    let hold_completed = objects[index].end_ms.map(|_| false);
                    assigned[index] = Some(MatchedObject {
                        judgment,
                        error: Some(error),
                        hold_completed,
                    });
                    if objects[index].end_ms.is_some() {
                        active_hold[lane] = Some(index);
                    }
                } else if active_hold[lane].is_some() {
                    // Repeated presses during a hold do not consume a later object.
                }
            }
            EventKind::Release => {
                if !held[lane] {
                    diagnostics.push(Diagnostic {
                        event_index,
                        code: "orphan_release".into(),
                        message: "release ignored without a held key".into(),
                    });
                    continue;
                }
                held[lane] = false;
                if let Some(index) = active_hold[lane].take() {
                    let completed = event.time_ms >= objects[index].end_ms.unwrap_or(i64::MAX);
                    if let Some(result) = assigned[index].as_mut() {
                        result.hold_completed = Some(completed);
                        if !completed && input.rules.hold_breaks_on_release {
                            result.judgment = Judgment::Miss;
                        }
                    }
                }
            }
        }
    }
    for (index, object) in objects.iter().enumerate() {
        if let Some(result) = assigned[index].as_mut() {
            if object.end_ms.is_some() && active_hold[usize::from(object.lane)] == Some(index) {
                result.hold_completed = Some(false);
                if input.rules.hold_breaks_on_release {
                    result.judgment = Judgment::Miss;
                }
            }
        } else {
            assigned[index] = Some(MatchedObject {
                judgment: Judgment::Miss,
                error: None,
                hold_completed: object.end_ms.map(|_| false),
            });
        }
    }
    let mut counts = JudgmentCounts::default();
    let mut score = 0u64;
    let mut combo = 0u32;
    let mut max_combo = 0u32;
    let mut errors = Vec::new();
    let mut ledger = Vec::with_capacity(objects.len());
    for (index, object) in objects.iter().enumerate() {
        let result = assigned[index]
            .as_ref()
            .expect("all objects receive a judgment");
        let weight = match result.judgment {
            Judgment::Marvelous => {
                counts.marvelous += 1;
                input.rules.weights.marvelous
            }
            Judgment::Perfect => {
                counts.perfect += 1;
                input.rules.weights.perfect
            }
            Judgment::Great => {
                counts.great += 1;
                input.rules.weights.great
            }
            Judgment::Good => {
                counts.good += 1;
                input.rules.weights.good
            }
            Judgment::Ok => {
                counts.ok += 1;
                input.rules.weights.ok
            }
            Judgment::Miss => {
                counts.miss += 1;
                input.rules.miss_weight
            }
        };
        score = score.checked_add(weight).ok_or("score overflow")?;
        if let Some(error) = result.error {
            errors.push(error as f64);
        }
        if result.judgment == Judgment::Miss {
            combo = 0;
        } else {
            combo = combo.checked_add(1).ok_or("combo overflow")?;
            max_combo = max_combo.max(combo);
        }
        ledger.push(ObjectJudgment {
            object_id: object.id,
            lane: object.lane,
            judgment: result.judgment,
            error_ms: result.error,
            hold_completed: result.hold_completed,
            combo,
            score,
        });
    }
    let maximum_score = (objects.len() as u64)
        .checked_mul(input.rules.weights.marvelous)
        .ok_or("maximum score overflow")?;
    let deviations = summarize(&errors);
    Ok(SimulationResult {
        schema_version: 1,
        rules_id: input.rules.id.clone(),
        total_score: score,
        maximum_score,
        accuracy: if maximum_score == 0 {
            1.0
        } else {
            score as f64 / maximum_score as f64
        },
        counts,
        max_combo,
        ending_combo: combo,
        deviations,
        ledger,
        diagnostics,
    })
}

fn summarize(values: &[f64]) -> DeviationSummary {
    if values.is_empty() {
        return DeviationSummary {
            sample_count: 0,
            mean_signed_error_ms: None,
            mean_absolute_error_ms: None,
            standard_deviation_ms: None,
        };
    }
    let count = values.len() as f64;
    let mean = values.iter().sum::<f64>() / count;
    let mean_absolute = values.iter().map(|value| value.abs()).sum::<f64>() / count;
    let variance = values
        .iter()
        .map(|value| (value - mean).powi(2))
        .sum::<f64>()
        / count;
    DeviationSummary {
        sample_count: values.len(),
        mean_signed_error_ms: Some(mean),
        mean_absolute_error_ms: Some(mean_absolute),
        standard_deviation_ms: Some(variance.sqrt()),
    }
}

fn validate(input: &SimulationInput) -> Result<(), String> {
    if input.schema_version != INPUT_SCHEMA_VERSION
        || input.chart.schema_version != INPUT_SCHEMA_VERSION
    {
        return Err("schema_version must be 1".into());
    }
    if !(1..=18).contains(&input.chart.lanes) {
        return Err("chart lanes must be between 1 and 18".into());
    }
    if input.chart.objects.len() > MAX_OBJECTS || input.events.len() > MAX_EVENTS {
        return Err("input exceeds object or event limit".into());
    }
    input.rules.validate()?;
    let mut ids = BTreeSet::new();
    for object in &input.chart.objects {
        if object.lane >= input.chart.lanes
            || object.end_ms.is_some_and(|end| end < object.start_ms)
            || !ids.insert(object.id)
        {
            return Err(format!("invalid or duplicate chart object {}", object.id));
        }
    }
    for (index, event) in input.events.iter().enumerate() {
        if event.lane >= input.chart.lanes {
            return Err(format!("event {index} has invalid lane"));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn simultaneous_boundaries_holds_duplicates_and_order_are_deterministic() {
        let input: SimulationInput =
            serde_json::from_str(include_str!("../fixtures/scenario.json")).unwrap();
        let result = simulate(&input).unwrap();
        assert_eq!(result.counts.marvelous, 2);
        assert_eq!(result.counts.perfect, 1);
        assert_eq!(result.counts.miss, 0);
        assert!(result
            .diagnostics
            .iter()
            .any(|diagnostic| diagnostic.code == "out_of_order"));
        assert!(result
            .diagnostics
            .iter()
            .any(|diagnostic| diagnostic.code == "duplicate_press"));
        assert_eq!(result.ledger[0].hold_completed, Some(true));
        assert_eq!(result, simulate(&input).unwrap());
    }
}
