//! Replay alignment and deterministic timing diagnostics for ManiaForge charts.
use mania_parser::{Chart, HitObject};
use serde::{Deserialize, Serialize};
use std::{fmt, str::FromStr};

pub const MAX_REPLAY_INPUT_BYTES: usize = 16 * 1024 * 1024;
pub const MAX_REPLAY_EVENTS: usize = 1_000_000;

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Action {
    Down,
    Up,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct ReplayEvent {
    pub time_ms: i64,
    pub column: u8,
    pub action: Action,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct Replay {
    pub keys: u8,
    pub events: Vec<ReplayEvent>,
}

impl Replay {
    /// Validate key range, lanes, chronological ordering, and balanced key state.
    pub fn validate(&self) -> Result<(), String> {
        if !(1..=18).contains(&self.keys) {
            return Err("key count must be between 1 and 18".into());
        }
        let mut held = vec![false; usize::from(self.keys)];
        let mut seen = std::collections::HashSet::new();
        for (index, event) in self.events.iter().enumerate() {
            if event.column >= self.keys {
                return Err(format!("event {index} has invalid lane"));
            }
            if index > 0 && event.time_ms < self.events[index - 1].time_ms {
                return Err("replay events must be time-ordered".into());
            }
            if !seen.insert((event.time_ms, event.column, event.action)) {
                return Err(format!("event {index} duplicates an earlier event"));
            }
            let state = &mut held[usize::from(event.column)];
            match event.action {
                Action::Down if *state => {
                    return Err(format!(
                        "key {} pressed twice without release",
                        event.column
                    ))
                }
                Action::Up if !*state => {
                    return Err(format!("key {} released without press", event.column))
                }
                Action::Down => *state = true,
                Action::Up => *state = false,
            }
        }
        Ok(())
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ReplayError {
    pub line: usize,
    pub message: String,
}
impl fmt::Display for ReplayError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "line {}: {}", self.line, self.message)
    }
}
impl std::error::Error for ReplayError {}
impl FromStr for Replay {
    type Err = ReplayError;
    fn from_str(input: &str) -> Result<Self, Self::Err> {
        parse(input)
    }
}

/// Parses MFR1 text. Event timestamps must be nondecreasing. Equal-time events
/// are ordered by input order, so simultaneous press/release behavior is stable.
pub fn parse(input: &str) -> Result<Replay, ReplayError> {
    if input.len() > MAX_REPLAY_INPUT_BYTES {
        return Err(ReplayError {
            line: 1,
            message: format!("input exceeds {MAX_REPLAY_INPUT_BYTES} byte limit"),
        });
    }
    let fail = |line, message: &str| ReplayError {
        line,
        message: message.into(),
    };
    let mut lines = input
        .lines()
        .enumerate()
        .filter(|(_, line)| !line.trim().is_empty() && !line.trim().starts_with('#'));
    let (line, header) = lines.next().ok_or_else(|| fail(1, "missing MFR1 header"))?;
    if header.trim() != "MFR1" {
        return Err(fail(line + 1, "expected MFR1 header"));
    }
    let (line, declaration) = lines
        .next()
        .ok_or_else(|| fail(2, "missing keys declaration"))?;
    let keys: u8 = declaration
        .trim()
        .strip_prefix("keys=")
        .ok_or_else(|| fail(line + 1, "expected keys=N"))?
        .parse()
        .map_err(|_| fail(line + 1, "invalid key count"))?;
    if !(1..=18).contains(&keys) {
        return Err(fail(line + 1, "key count must be between 1 and 18"));
    }
    let mut events = Vec::new();
    let mut previous_time = None;
    for (line, raw) in lines {
        if events.len() >= MAX_REPLAY_EVENTS {
            return Err(fail(line + 1, "replay exceeds event-count limit"));
        }
        let fields: Vec<_> = raw.trim().split(',').collect();
        if fields.len() != 3 {
            return Err(fail(line + 1, "event must be time_ms,column,down|up"));
        }
        let time_ms = fields[0]
            .parse::<i64>()
            .map_err(|_| fail(line + 1, "invalid timestamp"))?;
        let column = fields[1]
            .parse::<u8>()
            .map_err(|_| fail(line + 1, "invalid column"))?;
        if column >= keys {
            return Err(fail(line + 1, "column exceeds declared key count"));
        }
        let action = match fields[2] {
            "down" => Action::Down,
            "up" => Action::Up,
            _ => return Err(fail(line + 1, "action must be down or up")),
        };
        if previous_time.is_some_and(|prior| time_ms < prior) {
            return Err(fail(line + 1, "events must be time-ordered"));
        }
        previous_time = Some(time_ms);
        events.push(ReplayEvent {
            time_ms,
            column,
            action,
        });
    }
    Ok(Replay { keys, events })
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq)]
pub struct HitWindows {
    pub great_ms: i64,
    pub good_ms: i64,
    pub ok_ms: i64,
}
impl Default for HitWindows {
    fn default() -> Self {
        Self {
            great_ms: 22,
            good_ms: 50,
            ok_ms: 100,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Judgment {
    Great,
    Good,
    Ok,
    Miss,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct ObjectResult {
    pub object_index: usize,
    pub column: u8,
    pub time_ms: i64,
    pub is_hold: bool,
    pub judgment: Judgment,
    pub error_ms: Option<i64>,
    pub hold_error_ms: Option<i64>,
    pub hold_completed: Option<bool>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct JudgmentCounts {
    pub great: usize,
    pub good: usize,
    pub ok: usize,
    pub miss: usize,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct LaneSummary {
    pub column: u8,
    pub counts: JudgmentCounts,
    pub accuracy: f64,
    pub mean_signed_error_ms: Option<f64>,
    pub mean_absolute_error_ms: Option<f64>,
    pub holds_completed: usize,
    pub holds_broken: usize,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct HistogramBin {
    pub lower_ms: i64,
    pub upper_ms: i64,
    pub count: usize,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Analysis {
    pub schema_version: u32,
    pub total_objects: usize,
    pub counts: JudgmentCounts,
    /// Weighted score fraction: Great=1, Good=2/3, OK=1/3, Miss=0.
    pub accuracy: f64,
    pub unstable_rate_ms: Option<f64>,
    pub unstable_rate_sample_count: usize,
    pub unstable_rate_min_samples: usize,
    pub mean_signed_error_ms: Option<f64>,
    pub mean_absolute_error_ms: Option<f64>,
    pub standard_deviation_ms: Option<f64>,
    pub max_combo: usize,
    pub ending_combo: usize,
    pub diagnostics: Vec<EventDiagnostic>,
    pub windowed_instability: Vec<WindowedInstability>,
    pub hit_error_histogram: Vec<HistogramBin>,
    pub lanes: Vec<LaneSummary>,
    pub objects: Vec<ObjectResult>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct EventDiagnostic {
    pub event_index: usize,
    pub time_ms: i64,
    pub column: u8,
    pub code: String,
    pub message: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct WindowedInstability {
    pub start_ms: i64,
    pub end_ms: i64,
    pub sample_count: usize,
    pub standard_deviation_ms: f64,
}

/// Game rules are deliberately separate from the analyzer's timing metrics.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct ScoringProfile {
    pub schema_version: u32,
    pub name: String,
    /// Inclusive absolute-error limits, ordered from highest to lowest tier.
    pub windows: ScoringWindows,
    pub weights: ScoreWeights,
    pub miss_score: u64,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct ScoringWindows {
    pub marvelous_ms: i64,
    pub perfect_ms: i64,
    pub great_ms: i64,
    pub good_ms: i64,
    pub ok_ms: i64,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct ScoreWeights {
    pub marvelous: u64,
    pub perfect: u64,
    pub great: u64,
    pub good: u64,
    pub ok: u64,
}

impl Default for ScoringProfile {
    fn default() -> Self {
        Self {
            schema_version: 1,
            name: "maniaforge_v1".into(),
            windows: ScoringWindows {
                marvelous_ms: 10,
                perfect_ms: 22,
                great_ms: 50,
                good_ms: 80,
                ok_ms: 100,
            },
            weights: ScoreWeights {
                marvelous: 1000,
                perfect: 950,
                great: 800,
                good: 500,
                ok: 200,
            },
            miss_score: 0,
        }
    }
}

impl ScoringProfile {
    pub fn validate(&self) -> Result<(), String> {
        let w = self.windows;
        if self.schema_version != 1 {
            return Err("unsupported scoring profile schema_version".into());
        }
        if self.name.trim().is_empty() {
            return Err("scoring profile name must not be empty".into());
        }
        if w.marvelous_ms < 0
            || w.perfect_ms < w.marvelous_ms
            || w.great_ms < w.perfect_ms
            || w.good_ms < w.great_ms
            || w.ok_ms < w.good_ms
        {
            return Err("scoring windows must be nonnegative and ordered marvelous <= perfect <= great <= good <= ok".into());
        }
        if [
            self.weights.marvelous,
            self.weights.perfect,
            self.weights.great,
            self.weights.good,
            self.weights.ok,
        ]
        .into_iter()
        .any(|weight| weight == 0)
        {
            return Err("judgment weights must be positive".into());
        }
        if self.miss_score > self.weights.ok {
            return Err("miss score must not exceed the OK weight".into());
        }
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ScoringJudgment {
    Marvelous,
    Perfect,
    Great,
    Good,
    Ok,
    Miss,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct ScoringSummary {
    pub schema_version: u32,
    pub profile_name: String,
    pub profile_schema_version: u32,
    pub total_score: u64,
    pub maximum_score: u64,
    pub accuracy: f64,
    pub counts: ScoringCounts,
    pub timing_histogram: Vec<HistogramBin>,
    pub analysis_schema_version: u32,
    pub analysis_mean_signed_error_ms: Option<f64>,
    pub analysis_mean_absolute_error_ms: Option<f64>,
    pub analysis_standard_deviation_ms: Option<f64>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct ScoringCounts {
    pub marvelous: usize,
    pub perfect: usize,
    pub great: usize,
    pub good: usize,
    pub ok: usize,
    pub miss: usize,
}

pub fn score(analysis: &Analysis, profile: &ScoringProfile) -> Result<ScoringSummary, String> {
    profile.validate()?;
    if analysis.schema_version != 1 {
        return Err("unsupported analysis schema_version".into());
    }
    let weights = profile.weights;
    let mut counts = ScoringCounts::default();
    let mut total_score = 0u64;
    let mut errors = Vec::new();
    for object in &analysis.objects {
        let judgment = match object.error_ms {
            None => ScoringJudgment::Miss,
            Some(error) => {
                errors.push(error as f64);
                let magnitude = error.unsigned_abs();
                let w = profile.windows;
                if magnitude <= w.marvelous_ms as u64 {
                    ScoringJudgment::Marvelous
                } else if magnitude <= w.perfect_ms as u64 {
                    ScoringJudgment::Perfect
                } else if magnitude <= w.great_ms as u64 {
                    ScoringJudgment::Great
                } else if magnitude <= w.good_ms as u64 {
                    ScoringJudgment::Good
                } else if magnitude <= w.ok_ms as u64 {
                    ScoringJudgment::Ok
                } else {
                    ScoringJudgment::Miss
                }
            }
        };
        let points = match judgment {
            ScoringJudgment::Marvelous => {
                counts.marvelous += 1;
                weights.marvelous
            }
            ScoringJudgment::Perfect => {
                counts.perfect += 1;
                weights.perfect
            }
            ScoringJudgment::Great => {
                counts.great += 1;
                weights.great
            }
            ScoringJudgment::Good => {
                counts.good += 1;
                weights.good
            }
            ScoringJudgment::Ok => {
                counts.ok += 1;
                weights.ok
            }
            ScoringJudgment::Miss => {
                counts.miss += 1;
                profile.miss_score
            }
        };
        total_score = total_score
            .checked_add(points)
            .ok_or("score total overflow")?;
    }
    let maximum_score = (analysis.total_objects as u64)
        .checked_mul(weights.marvelous)
        .ok_or("maximum score overflow")?;
    let accuracy = if maximum_score == 0 {
        1.0
    } else {
        total_score as f64 / maximum_score as f64
    };
    Ok(ScoringSummary {
        schema_version: 1,
        profile_name: profile.name.clone(),
        profile_schema_version: profile.schema_version,
        total_score,
        maximum_score,
        accuracy,
        counts,
        timing_histogram: histogram(&errors, 10),
        analysis_schema_version: analysis.schema_version,
        analysis_mean_signed_error_ms: analysis.mean_signed_error_ms,
        analysis_mean_absolute_error_ms: analysis.mean_absolute_error_ms,
        analysis_standard_deviation_ms: analysis.standard_deviation_ms,
    })
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct AnalysisConfig {
    pub windows: HitWindows,
    pub histogram_bin_width_ms: u32,
    pub unstable_rate_min_samples: usize,
    pub instability_window_ms: u32,
}
impl Default for AnalysisConfig {
    fn default() -> Self {
        Self {
            windows: HitWindows::default(),
            histogram_bin_width_ms: 10,
            unstable_rate_min_samples: 2,
            instability_window_ms: 1000,
        }
    }
}

pub fn analyze(chart: &Chart, replay: &Replay, windows: HitWindows) -> Result<Analysis, String> {
    analyze_with_config(
        chart,
        replay,
        AnalysisConfig {
            windows,
            ..AnalysisConfig::default()
        },
    )
}

pub fn analyze_with_config(
    chart: &Chart,
    replay: &Replay,
    config: AnalysisConfig,
) -> Result<Analysis, String> {
    validate(chart, replay, config)?;
    let keys = usize::from(replay.keys);
    let mut downs: Vec<Vec<(i64, usize)>> = vec![Vec::new(); keys];
    let mut press_release = vec![None; replay.events.len()];
    let mut held_since: Vec<Option<(i64, usize)>> = vec![None; keys];
    for (event_index, event) in replay.events.iter().enumerate() {
        let lane = usize::from(event.column);
        match event.action {
            Action::Down => {
                if held_since[lane]
                    .replace((event.time_ms, event_index))
                    .is_some()
                {
                    return Err(format!(
                        "key {} pressed twice without release",
                        event.column
                    ));
                }
                downs[lane].push((event.time_ms, event_index));
            }
            Action::Up => {
                let Some((_, press_index)) = held_since[lane].take() else {
                    return Err(format!("key {} released without press", event.column));
                };
                press_release[press_index] = Some(event.time_ms);
            }
        }
    }
    let mut cursors = vec![0usize; keys];
    let mut consumed_downs = vec![false; replay.events.len()];
    // A press may fall within the configured window of multiple same-lane
    // objects. The analyzer resolves it deterministically by nearest error;
    // ties go to the earlier chart object and then the earlier replay event.
    let mut ambiguous_downs = vec![false; replay.events.len()];
    let mut object_times_by_lane = vec![Vec::new(); keys];
    for object in &chart.hit_objects {
        object_times_by_lane[usize::from(object.column)].push(object.time);
    }
    for (event_index, event) in replay.events.iter().enumerate() {
        if event.action != Action::Down {
            continue;
        }
        let lane_times = &object_times_by_lane[usize::from(event.column)];
        let lower_bound = event.time_ms.saturating_sub(config.windows.ok_ms);
        let eligible = lane_times
            .iter()
            .skip(lane_times.partition_point(|time| *time < lower_bound))
            .take_while(|time| **time <= event.time_ms.saturating_add(config.windows.ok_ms))
            .filter(|time| event.time_ms.abs_diff(**time) <= config.windows.ok_ms as u64)
            .take(2)
            .count();
        ambiguous_downs[event_index] = eligible > 1;
    }
    let mut per_lane: Vec<Vec<ObjectResult>> = vec![Vec::new(); keys];
    let mut objects = Vec::with_capacity(chart.hit_objects.len());
    let mut errors = Vec::new();
    for (index, object) in chart.hit_objects.iter().enumerate() {
        let lane = usize::from(object.column);
        let lane_downs = &downs[lane];
        let remaining = &lane_downs[cursors[lane]..];
        let insertion = remaining.partition_point(|(time, _)| *time < object.time);
        let candidate = [
            insertion.checked_sub(1),
            (insertion < remaining.len()).then_some(insertion),
        ]
        .into_iter()
        .flatten()
        .map(|offset| (cursors[lane] + offset, lane_downs[cursors[lane] + offset]))
        .filter(|(_, (time, _))| time.abs_diff(object.time) <= config.windows.ok_ms as u64)
        .min_by_key(|(event_index, (time, _))| (time.abs_diff(object.time), *time, *event_index));
        let (judgment, error_ms, hold_error_ms, hold_completed) =
            if let Some((lane_event_index, (time, replay_index))) = candidate {
                cursors[lane] = lane_event_index + 1;
                consumed_downs[replay_index] = true;
                let error = time.saturating_sub(object.time);
                errors.push(error as f64);
                let magnitude = error.unsigned_abs();
                let judgment = if magnitude <= config.windows.great_ms as u64 {
                    Judgment::Great
                } else if magnitude <= config.windows.good_ms as u64 {
                    Judgment::Good
                } else {
                    Judgment::Ok
                };
                let (tail_error, completed) = if object.is_hold {
                    let release = press_release[replay_index];
                    match release {
                        Some(release) => (
                            Some(release.saturating_sub(object.end_time)),
                            Some(release >= object.end_time),
                        ),
                        None => (None, Some(false)),
                    }
                } else {
                    (None, None)
                };
                (judgment, Some(error), tail_error, completed)
            } else {
                (Judgment::Miss, None, None, object.is_hold.then_some(false))
            };
        let result = ObjectResult {
            object_index: index,
            column: object.column,
            time_ms: object.time,
            is_hold: object.is_hold,
            judgment,
            error_ms,
            hold_error_ms,
            hold_completed,
        };
        per_lane[lane].push(result.clone());
        objects.push(result);
    }
    let counts = count(&objects);
    let mut combo = 0usize;
    let mut max_combo = 0usize;
    for object in &objects {
        if object.judgment == Judgment::Miss {
            combo = 0;
        } else {
            combo += 1;
            max_combo = max_combo.max(combo);
        }
    }
    let stats = timing_stats(&errors);
    let lanes = per_lane
        .into_iter()
        .enumerate()
        .map(|(column, results)| lane_summary(column as u8, results))
        .collect();
    let histogram = histogram(&errors, config.histogram_bin_width_ms);
    let mut diagnostics: Vec<EventDiagnostic> = replay
        .events
        .iter()
        .enumerate()
        .filter(|(index, event)| event.action == Action::Down && !consumed_downs[*index])
        .map(|(event_index, event)| EventDiagnostic {
            event_index,
            time_ms: event.time_ms,
            column: event.column,
            code: "unmatched_press".into(),
            message: "press did not align with a chart object".into(),
        })
        .collect();
    diagnostics.extend(
        replay
            .events
            .iter()
            .enumerate()
            .filter(|(index, event)| {
                event.action == Action::Down && ambiguous_downs[*index]
            })
            .map(|(event_index, event)| EventDiagnostic {
                event_index,
                time_ms: event.time_ms,
                column: event.column,
                code: "ambiguous_match".into(),
                message: "press is within the hit window of multiple objects; nearest error wins, with earlier chart order breaking ties".into(),
            }),
    );
    let mut active_press = vec![None; keys];
    for (event_index, event) in replay.events.iter().enumerate() {
        let lane = usize::from(event.column);
        match event.action {
            Action::Down => active_press[lane] = Some(event_index),
            Action::Up => {
                if active_press[lane].is_none() {
                    diagnostics.push(EventDiagnostic {
                        event_index,
                        time_ms: event.time_ms,
                        column: event.column,
                        code: "unmatched_release".into(),
                        message:
                            "release belongs to a press that did not align with a chart object"
                                .into(),
                    });
                }
                active_press[lane] = None;
            }
        }
    }
    let windowed_instability = windowed_instability(&objects, config.instability_window_ms);
    let sample_count = errors.len();
    let ur =
        (sample_count >= config.unstable_rate_min_samples).then_some(stats.2.unwrap_or_default());
    Ok(Analysis {
        schema_version: 1,
        total_objects: objects.len(),
        accuracy: accuracy(&counts, objects.len()),
        counts,
        unstable_rate_ms: ur,
        unstable_rate_sample_count: sample_count,
        unstable_rate_min_samples: config.unstable_rate_min_samples,
        mean_signed_error_ms: stats.0,
        mean_absolute_error_ms: stats.1,
        standard_deviation_ms: stats.2,
        max_combo,
        ending_combo: combo,
        diagnostics,
        windowed_instability,
        hit_error_histogram: histogram,
        lanes,
        objects,
    })
}

fn validate(chart: &Chart, replay: &Replay, config: AnalysisConfig) -> Result<(), String> {
    if chart.keys != replay.keys {
        return Err("chart and replay key counts differ".into());
    }
    if !(1..=18).contains(&replay.keys) {
        return Err("key count must be between 1 and 18".into());
    }
    let w = config.windows;
    if w.great_ms < 0 || w.good_ms < w.great_ms || w.ok_ms < w.good_ms {
        return Err("hit windows must be nonnegative and ordered".into());
    }
    if config.histogram_bin_width_ms == 0 {
        return Err("histogram bin width must be positive".into());
    }
    if config.unstable_rate_min_samples == 0 {
        return Err("unstable-rate minimum samples must be positive".into());
    }
    if config.instability_window_ms == 0 {
        return Err("instability window must be positive".into());
    }
    if chart
        .hit_objects
        .iter()
        .any(|o| o.column >= chart.keys || (o.is_hold && o.end_time < o.time))
    {
        return Err("chart contains invalid lane or hold timing".into());
    }
    if chart
        .hit_objects
        .windows(2)
        .any(|pair| pair[0].time > pair[1].time)
    {
        return Err("chart objects must be time-ordered".into());
    }
    replay.validate()?;
    Ok(())
}

fn count(objects: &[ObjectResult]) -> JudgmentCounts {
    let mut result = JudgmentCounts::default();
    for object in objects {
        match object.judgment {
            Judgment::Great => result.great += 1,
            Judgment::Good => result.good += 1,
            Judgment::Ok => result.ok += 1,
            Judgment::Miss => result.miss += 1,
        }
    }
    result
}
fn accuracy(counts: &JudgmentCounts, total: usize) -> f64 {
    if total == 0 {
        return 1.0;
    }
    (counts.great as f64 + counts.good as f64 * (2.0 / 3.0) + counts.ok as f64 / 3.0) / total as f64
}
fn timing_stats(errors: &[f64]) -> (Option<f64>, Option<f64>, Option<f64>) {
    if errors.is_empty() {
        return (None, None, None);
    }
    let mean = errors.iter().sum::<f64>() / errors.len() as f64;
    let mean_abs = errors.iter().map(|error| error.abs()).sum::<f64>() / errors.len() as f64;
    let deviation = (errors
        .iter()
        .map(|error| (error - mean).powi(2))
        .sum::<f64>()
        / errors.len() as f64)
        .sqrt();
    (Some(mean), Some(mean_abs), Some(deviation))
}
fn windowed_instability(objects: &[ObjectResult], window_ms: u32) -> Vec<WindowedInstability> {
    let width = i64::from(window_ms);
    let mut windows = std::collections::BTreeMap::<i64, Vec<f64>>::new();
    for object in objects {
        if let Some(error) = object.error_ms {
            let start = object.time_ms.div_euclid(width) * width;
            windows.entry(start).or_default().push(error as f64);
        }
    }
    windows
        .into_iter()
        .map(|(start, errors)| {
            let deviation = timing_stats(&errors).2.unwrap_or_default();
            WindowedInstability {
                start_ms: start,
                end_ms: start.saturating_add(width),
                sample_count: errors.len(),
                standard_deviation_ms: deviation,
            }
        })
        .collect()
}
fn histogram(errors: &[f64], width: u32) -> Vec<HistogramBin> {
    let mut bins = std::collections::BTreeMap::<i64, usize>::new();
    let width = i64::from(width);
    for error in errors {
        let start = ((*error as i64).div_euclid(width)) * width;
        *bins.entry(start).or_default() += 1;
    }
    bins.into_iter()
        .map(|(lower, count)| HistogramBin {
            lower_ms: lower,
            upper_ms: lower + width,
            count,
        })
        .collect()
}
fn lane_summary(column: u8, objects: Vec<ObjectResult>) -> LaneSummary {
    let counts = count(&objects);
    let errors: Vec<f64> = objects
        .iter()
        .filter_map(|object| object.error_ms.map(|error| error as f64))
        .collect();
    let (mean, mean_abs, _) = timing_stats(&errors);
    let holds_completed = objects
        .iter()
        .filter(|object| object.hold_completed == Some(true))
        .count();
    let holds_broken = objects
        .iter()
        .filter(|object| object.hold_completed == Some(false))
        .count();
    LaneSummary {
        column,
        accuracy: accuracy(&counts, objects.len()),
        counts,
        mean_signed_error_ms: mean,
        mean_absolute_error_ms: mean_abs,
        holds_completed,
        holds_broken,
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct JsonChart {
    pub keys: u8,
    pub objects: Vec<JsonObject>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct JsonObject {
    pub time_ms: i64,
    pub column: u8,
    #[serde(default)]
    pub end_time_ms: Option<i64>,
}
impl From<JsonChart> for Chart {
    fn from(input: JsonChart) -> Self {
        Self {
            keys: input.keys,
            hit_objects: input
                .objects
                .into_iter()
                .map(|object| HitObject {
                    time: object.time_ms,
                    end_time: object.end_time_ms.unwrap_or(object.time_ms),
                    column: object.column,
                    is_hold: object.end_time_ms.is_some(),
                })
                .collect(),
            ..Chart::default()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn chart() -> Chart {
        Chart {
            keys: 2,
            hit_objects: vec![
                HitObject {
                    time: 100,
                    end_time: 100,
                    column: 0,
                    is_hold: false,
                },
                HitObject {
                    time: 200,
                    end_time: 300,
                    column: 1,
                    is_hold: true,
                },
                HitObject {
                    time: 400,
                    end_time: 400,
                    column: 0,
                    is_hold: false,
                },
            ],
            ..Chart::default()
        }
    }
    #[test]
    fn scoring_uses_inclusive_profile_boundaries_and_rejects_invalid_windows() {
        let objects = [0, 10, 11, 22, 23, 50, 51, 80, 81, 100, 101]
            .iter()
            .enumerate()
            .map(|(index, error)| ObjectResult {
                object_index: index,
                column: 0,
                time_ms: 0,
                is_hold: false,
                judgment: Judgment::Great,
                error_ms: Some(*error),
                hold_error_ms: None,
                hold_completed: None,
            })
            .collect();
        let analysis = Analysis {
            schema_version: 1,
            total_objects: 11,
            counts: JudgmentCounts::default(),
            accuracy: 0.0,
            unstable_rate_ms: None,
            unstable_rate_sample_count: 0,
            unstable_rate_min_samples: 2,
            mean_signed_error_ms: Some(0.0),
            mean_absolute_error_ms: Some(0.0),
            standard_deviation_ms: Some(0.0),
            max_combo: 0,
            ending_combo: 0,
            diagnostics: vec![],
            windowed_instability: vec![],
            hit_error_histogram: vec![],
            lanes: vec![],
            objects,
        };
        let result = score(&analysis, &ScoringProfile::default()).unwrap();
        assert_eq!(
            result.counts,
            ScoringCounts {
                marvelous: 2,
                perfect: 2,
                great: 2,
                good: 2,
                ok: 2,
                miss: 1
            }
        );
        let mut invalid = ScoringProfile::default();
        invalid.windows.perfect_ms = invalid.windows.marvelous_ms - 1;
        assert!(score(&analysis, &invalid).unwrap_err().contains("ordered"));
        invalid = ScoringProfile::default();
        invalid.windows.ok_ms = -1;
        assert!(invalid.validate().is_err());
    }
    #[test]
    fn alignment_reports_timing_histogram_holds_and_lane_summaries() {
        let replay = Replay {
            keys: 2,
            events: vec![
                ReplayEvent {
                    time_ms: 100,
                    column: 0,
                    action: Action::Down,
                },
                ReplayEvent {
                    time_ms: 100,
                    column: 0,
                    action: Action::Up,
                },
                ReplayEvent {
                    time_ms: 210,
                    column: 1,
                    action: Action::Down,
                },
                ReplayEvent {
                    time_ms: 320,
                    column: 1,
                    action: Action::Up,
                },
            ],
        };
        let result = analyze(&chart(), &replay, HitWindows::default()).unwrap();
        assert_eq!(
            result.counts,
            JudgmentCounts {
                great: 2,
                good: 0,
                ok: 0,
                miss: 1
            }
        );
        assert_eq!(result.mean_signed_error_ms, Some(5.0));
        assert_eq!(
            result
                .hit_error_histogram
                .iter()
                .map(|bin| bin.count)
                .sum::<usize>(),
            2
        );
        assert_eq!(result.lanes[1].holds_completed, 1);
        assert_eq!(result.schema_version, 1);
    }
    #[test]
    fn insufficient_samples_are_explicit_and_event_order_is_validated() {
        let replay = Replay {
            keys: 2,
            events: vec![ReplayEvent {
                time_ms: 100,
                column: 0,
                action: Action::Down,
            }],
        };
        let result = analyze(&chart(), &replay, HitWindows::default()).unwrap();
        assert_eq!(result.unstable_rate_ms, None);
        let invalid = Replay {
            keys: 2,
            events: vec![
                ReplayEvent {
                    time_ms: 2,
                    column: 0,
                    action: Action::Down,
                },
                ReplayEvent {
                    time_ms: 1,
                    column: 0,
                    action: Action::Up,
                },
            ],
        };
        assert!(analyze(&chart(), &invalid, HitWindows::default()).is_err());
    }

    #[test]
    fn reports_unmatched_presses_combo_and_windowed_instability() {
        let chart = Chart {
            keys: 1,
            hit_objects: vec![HitObject {
                time: 100,
                end_time: 100,
                column: 0,
                is_hold: false,
            }],
            ..Chart::default()
        };
        let replay = Replay {
            keys: 1,
            events: vec![
                ReplayEvent {
                    time_ms: 100,
                    column: 0,
                    action: Action::Down,
                },
                ReplayEvent {
                    time_ms: 100,
                    column: 0,
                    action: Action::Up,
                },
                ReplayEvent {
                    time_ms: 200,
                    column: 0,
                    action: Action::Down,
                },
                ReplayEvent {
                    time_ms: 200,
                    column: 0,
                    action: Action::Up,
                },
            ],
        };
        let result = analyze(&chart, &replay, HitWindows::default()).unwrap();
        assert_eq!(result.max_combo, 1);
        assert_eq!(result.ending_combo, 1);
        assert_eq!(result.diagnostics.len(), 1);
        assert_eq!(result.diagnostics[0].code, "unmatched_press");
        assert_eq!(result.windowed_instability.len(), 1);
        assert_eq!(result.windowed_instability[0].sample_count, 1);
    }
}
