use mania_parser::{Chart, DiagnosticCode, HitObject, Metadata, TimingPoint};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct BeatGrid {
    pub start_ms: i64,
    pub beat_length_ms: f64,
    pub beats: usize,
    pub subdivision: u8,
    #[serde(default)]
    pub onset_strength: Vec<f64>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Constraints {
    pub keys: u8,
    pub seed: u64,
    pub notes_per_beat: f64,
    pub max_notes_per_beat: usize,
    pub max_jack_ratio: f64,
    pub max_hand_imbalance: f64,
    pub hold_probability: f64,
    pub hold_beats: f64,
}

impl Default for Constraints {
    fn default() -> Self {
        Self {
            keys: 4,
            seed: 1,
            notes_per_beat: 1.0,
            max_notes_per_beat: 3,
            max_jack_ratio: 0.45,
            max_hand_imbalance: 0.2,
            hold_probability: 0.0,
            hold_beats: 2.0,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct GenerationReport {
    pub seed: u64,
    pub notes: usize,
    pub repaired: usize,
    pub hand_balance: [f64; 2],
    pub max_density: usize,
    /// Human-readable constraint failures in the final chart. Generation can still
    /// return a chart when a target is infeasible; callers can inspect these.
    #[serde(default)]
    pub violations: Vec<ConstraintViolation>,
    #[serde(default)]
    pub density_profile: Vec<DensitySample>,
    #[serde(default)]
    pub provenance: GenerationProvenance,
    #[serde(default)]
    pub pattern_targets: Vec<PatternTargetResult>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct GenerationProvenance {
    pub algorithm: String,
    pub schema_version: u8,
    pub input_onsets: usize,
    pub seed: u64,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct ConstraintViolation {
    pub code: String,
    pub message: String,
    pub count: usize,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct DensitySample {
    pub beat: usize,
    pub notes: usize,
}

/// Event candidate suitable for feeding the generator independently of audio
/// analysis. Times are absolute milliseconds and strengths must be nonnegative.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq)]
pub struct OnsetCandidate {
    pub time_ms: i64,
    pub strength: f64,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct GenerationConfig {
    pub grid: BeatGrid,
    pub keys: u8,
    pub seed: u64,
    pub target_notes_per_beat: f64,
    pub max_notes_per_beat: usize,
    pub max_jack_ratio: f64,
    pub max_hand_imbalance: f64,
    pub hold_probability: f64,
    pub hold_beats: f64,
    #[serde(default = "default_spacing")]
    pub minimum_spacing_ms: u32,
    #[serde(default = "default_patterns")]
    pub patterns: Vec<PatternPrimitive>,
    #[serde(default)]
    pub pattern_targets: Vec<PatternTarget>,
}

/// Desired share of ticks assigned to a primitive. Weights control how strongly
/// candidate selection favors matching each share.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct PatternTarget {
    pub pattern: PatternPrimitive,
    pub proportion: f64,
    #[serde(default = "default_pattern_weight")]
    pub weight: f64,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct PatternTargetResult {
    pub pattern: PatternPrimitive,
    pub target_proportion: f64,
    pub actual_proportion: f64,
    pub weighted_error: f64,
    pub unmet: bool,
    pub relaxed: bool,
}

/// Stable, versioned input accepted by the JSON command line interface.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct GenerationRequest {
    pub schema_version: u8,
    pub config: GenerationConfig,
}

/// Stable output containing the generated chart, diagnostics, and scored targets.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct GenerationResult {
    pub schema_version: u8,
    pub chart: Chart,
    pub report: GenerationReport,
    pub diagnostics: Vec<PlacementDiagnostic>,
}

impl GenerationRequest {
    pub fn generate(&self) -> Result<GenerationResult, String> {
        if self.schema_version != 1 {
            return Err(format!(
                "unsupported generation request schema version {}",
                self.schema_version
            ));
        }
        let generated = generate_detailed(&self.config)?;
        Ok(GenerationResult {
            schema_version: 1,
            chart: generated.chart,
            report: generated.report,
            diagnostics: generated.diagnostics,
        })
    }
}

impl GenerationConfig {
    pub fn validate(&self) -> Result<(), String> {
        if !(1..=18).contains(&self.keys) {
            return Err("keys must be between 1 and 18".into());
        }
        for (name, value) in [
            ("target_notes_per_beat", self.target_notes_per_beat),
            ("max_jack_ratio", self.max_jack_ratio),
            ("max_hand_imbalance", self.max_hand_imbalance),
            ("hold_probability", self.hold_probability),
            ("hold_beats", self.hold_beats),
        ] {
            if !value.is_finite() || value < 0.0 {
                return Err(format!("{name} must be finite and nonnegative"));
            }
        }
        if self.max_jack_ratio > 1.0
            || self.max_hand_imbalance > 1.0
            || self.hold_probability > 1.0
            || self.target_notes_per_beat > self.max_notes_per_beat as f64
        {
            return Err("constraint ratios must be at most one and target density cannot exceed maximum density".into());
        }
        if !self.grid.beat_length_ms.is_finite()
            || self.grid.beat_length_ms <= 0.0
            || self.grid.beats == 0
            || self.grid.subdivision == 0
        {
            return Err("beat grid needs positive finite timing, beats, and subdivision".into());
        }
        if self.pattern_targets.iter().any(|target| {
            !target.proportion.is_finite()
                || target.proportion < 0.0
                || !target.weight.is_finite()
                || target.weight < 0.0
        }) {
            return Err(
                "pattern target proportions and weights must be finite and nonnegative".into(),
            );
        }
        if !self.grid.onset_strength.is_empty()
            && self
                .grid
                .onset_strength
                .iter()
                .any(|value| !value.is_finite() || *value < 0.0)
        {
            return Err("onset strengths must be finite and nonnegative".into());
        }
        let ticks = self
            .grid
            .beats
            .checked_mul(usize::from(self.grid.subdivision))
            .ok_or_else(|| "beat grid tick count overflows".to_owned())?;
        if !self.grid.onset_strength.is_empty() && self.grid.onset_strength.len() != ticks {
            return Err("onset strength count must match beat grid ticks".into());
        }
        Ok(())
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum UnsupportedPolicy {
    Reject,
    Drop,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ConversionReport {
    pub chart: Chart,
    pub dropped_events: Vec<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum PatternPrimitive {
    Single,
    Chord,
    Stream,
}

fn default_spacing() -> u32 {
    0
}
fn default_patterns() -> Vec<PatternPrimitive> {
    vec![PatternPrimitive::Single]
}
fn default_pattern_weight() -> f64 {
    1.0
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct PlacementDiagnostic {
    pub tick: usize,
    pub pattern: PatternPrimitive,
    pub placed: usize,
    pub reason: Option<String>,
}

#[derive(Clone, Debug)]
pub struct DetailedGeneration {
    pub chart: Chart,
    pub report: GenerationReport,
    pub diagnostics: Vec<PlacementDiagnostic>,
}

fn select_pattern_schedule(
    config: &GenerationConfig,
    ticks: usize,
    rng: &mut Rng,
) -> Vec<PatternPrimitive> {
    if config.pattern_targets.is_empty() {
        return (0..ticks)
            .map(|_| config.patterns[rng.index(config.patterns.len())].clone())
            .collect();
    }
    let mut best = Vec::new();
    let mut best_score = f64::INFINITY;
    for _ in 0..32 {
        let candidate: Vec<_> = (0..ticks)
            .map(|_| config.patterns[rng.index(config.patterns.len())].clone())
            .collect();
        let score = config
            .pattern_targets
            .iter()
            .map(|target| {
                let actual = if ticks == 0 {
                    0.0
                } else {
                    candidate
                        .iter()
                        .filter(|pattern| **pattern == target.pattern)
                        .count() as f64
                        / ticks as f64
                };
                (actual - target.proportion).abs() * target.weight
            })
            .sum::<f64>();
        if score < best_score {
            best = candidate;
            best_score = score;
        }
    }
    best
}

fn score_pattern_targets(
    config: &GenerationConfig,
    diagnostics: &[PlacementDiagnostic],
    ticks: usize,
) -> Vec<PatternTargetResult> {
    config
        .pattern_targets
        .iter()
        .map(|target| {
            let actual = if ticks == 0 {
                0.0
            } else {
                diagnostics
                    .iter()
                    .filter(|diagnostic| {
                        diagnostic.pattern == target.pattern && diagnostic.placed > 0
                    })
                    .count() as f64
                    / ticks as f64
            };
            let capable = config.patterns.contains(&target.pattern)
                && !(target.pattern == PatternPrimitive::Chord && config.keys < 2)
                && !(target.pattern == PatternPrimitive::Stream && config.grid.subdivision < 2);
            let error = (actual - target.proportion).abs();
            PatternTargetResult {
                pattern: target.pattern.clone(),
                target_proportion: target.proportion,
                actual_proportion: actual,
                weighted_error: error * target.weight,
                unmet: actual + f64::EPSILON < target.proportion,
                relaxed: !capable,
            }
        })
        .collect()
}

pub fn generate_detailed(config: &GenerationConfig) -> Result<DetailedGeneration, String> {
    config.validate()?;
    if config.patterns.is_empty() {
        return Err("at least one pattern primitive is required".into());
    }
    let target_total: f64 = config
        .pattern_targets
        .iter()
        .map(|target| target.proportion)
        .sum();
    if target_total > 1.0 + f64::EPSILON {
        return Err("pattern target proportions cannot sum to more than one".into());
    }
    let constraints = Constraints {
        keys: config.keys,
        seed: config.seed,
        notes_per_beat: config.target_notes_per_beat,
        max_notes_per_beat: config.max_notes_per_beat,
        max_jack_ratio: config.max_jack_ratio,
        max_hand_imbalance: config.max_hand_imbalance,
        hold_probability: config.hold_probability,
        hold_beats: config.hold_beats,
    };
    let (_, mut report) = generate(&config.grid, &constraints)?;
    let ticks = config
        .grid
        .beats
        .saturating_mul(usize::from(config.grid.subdivision));
    let mut rng = Rng(config.seed);
    let schedule = select_pattern_schedule(config, ticks, &mut rng);
    let mut rng = Rng(config.seed);
    let mut diagnostics = Vec::new();
    let mut placed = Vec::<HitObject>::new();
    for (tick, pattern) in schedule.iter().enumerate() {
        let time = config.grid.start_ms.saturating_add(
            (tick as f64 * config.grid.beat_length_ms / f64::from(config.grid.subdivision)).round()
                as i64,
        );
        let onset = config.grid.onset_strength.get(tick).copied().unwrap_or(1.0);
        let desired = match pattern {
            PatternPrimitive::Single => 1,
            PatternPrimitive::Chord => 2,
            PatternPrimitive::Stream => {
                1 + usize::from(tick % usize::from(config.grid.subdivision) != 0)
            }
        };
        let desired = desired
            .min(config.max_notes_per_beat)
            .min(usize::from(config.keys));
        let target_remaining =
            (config.grid.beats as f64 * config.target_notes_per_beat).round() as usize;
        let already_placed = placed.len();
        let desired = desired.min(target_remaining.saturating_sub(already_placed));
        if placed
            .iter()
            .filter(|p| {
                p.time >= time.saturating_sub(config.grid.beat_length_ms.round() as i64)
                    && p.time <= time
            })
            .count()
            >= config.max_notes_per_beat
            || onset == 0.0
            || desired == 0
        {
            diagnostics.push(PlacementDiagnostic {
                tick,
                pattern: pattern.clone(),
                placed: 0,
                reason: None,
            });
            continue;
        }
        let mut accepted = 0;
        let mut rejected_spacing = false;
        let mut columns: Vec<usize> = (0..usize::from(config.keys)).collect();
        for i in (1..columns.len()).rev() {
            let j = rng.index(i + 1);
            columns.swap(i, j);
        }
        for column in columns.into_iter().take(desired) {
            if placed.iter().any(|prior| {
                prior.time != time
                    && prior.time.abs_diff(time) < u64::from(config.minimum_spacing_ms)
            }) {
                rejected_spacing = true;
                continue;
            }
            let object = HitObject {
                time,
                end_time: time,
                column: column as u8,
                is_hold: false,
            };
            placed.push(object);
            accepted += 1;
        }
        diagnostics.push(PlacementDiagnostic {
            tick,
            pattern: pattern.clone(),
            placed: accepted,
            reason: rejected_spacing
                .then(|| format!("minimum spacing of {} ms", config.minimum_spacing_ms)),
        });
    }
    let mut chart = Chart {
        version: 14,
        keys: constraints.keys,
        metadata: Metadata {
            title: "Generated".into(),
            artist: "".into(),
            creator: "ManiaForge".into(),
            version: format!("seed-{}", constraints.seed),
            source: "".into(),
        },
        timing_points: vec![TimingPoint {
            time: config.grid.start_ms as f64,
            beat_length: config.grid.beat_length_ms,
            uninherited: true,
        }],
        hit_objects: placed,
        warnings: vec![],
    };
    chart.hit_objects.sort_by_key(|o| (o.time, o.column));
    let text = mania_parser::serialize(&chart);
    let parsed = mania_parser::parse(&text)
        .map_err(|e| format!("generated chart failed parser validation: {e}"))?;
    if parsed != chart {
        return Err("serialized chart did not round-trip".into());
    }
    report.notes = chart.hit_objects.len();
    report.repaired = diagnostics
        .iter()
        .filter(|diagnostic| diagnostic.placed == 0)
        .count();
    report.violations = analyze_constraints(&chart, &constraints, config.grid.beat_length_ms);
    report.pattern_targets = score_pattern_targets(config, &diagnostics, ticks);
    if chart.hit_objects.len()
        < (config.grid.beats as f64 * config.target_notes_per_beat).round() as usize
    {
        report.violations.push(ConstraintViolation {
            code: "target_density_unmet".into(),
            message: "placement constraints prevented reaching target note density".into(),
            count: ((config.grid.beats as f64 * config.target_notes_per_beat).round() as usize)
                .saturating_sub(chart.hit_objects.len()),
        });
    }
    Ok(DetailedGeneration {
        chart,
        report,
        diagnostics,
    })
}

pub fn generate_osu(config: &GenerationConfig) -> Result<(String, DetailedGeneration), String> {
    let generated = generate_detailed(config)?;
    Ok((mania_parser::serialize(&generated.chart), generated))
}

pub fn generate(
    grid: &BeatGrid,
    constraints: &Constraints,
) -> Result<(Chart, GenerationReport), String> {
    let config = GenerationConfig {
        grid: grid.clone(),
        keys: constraints.keys,
        seed: constraints.seed,
        target_notes_per_beat: constraints.notes_per_beat,
        max_notes_per_beat: constraints.max_notes_per_beat,
        max_jack_ratio: constraints.max_jack_ratio,
        max_hand_imbalance: constraints.max_hand_imbalance,
        hold_probability: constraints.hold_probability,
        hold_beats: constraints.hold_beats,
        minimum_spacing_ms: 0,
        patterns: default_patterns(),
        pattern_targets: vec![],
    };
    config.validate()?;
    if !grid.beat_length_ms.is_finite()
        || grid.beat_length_ms <= 0.0
        || grid.beats == 0
        || grid.subdivision == 0
    {
        return Err("beat grid needs positive finite timing, beats, and subdivision".into());
    }
    if !grid.onset_strength.is_empty()
        && grid
            .onset_strength
            .iter()
            .any(|v| !v.is_finite() || *v < 0.0)
    {
        return Err("onset strengths must be finite and nonnegative".into());
    }
    let mut rng = Rng(constraints.seed);
    let ticks = grid.beats.saturating_mul(usize::from(grid.subdivision));
    let target = (grid.beats as f64 * constraints.notes_per_beat).round() as usize;
    let mut objects: Vec<HitObject> = Vec::new();
    let mut load = vec![0usize; usize::from(constraints.keys)];
    let mut repaired = 0;
    for tick in 0..ticks {
        let onset = grid.onset_strength.get(tick).copied().unwrap_or(1.0);
        let probability = if ticks == 0 {
            0.0
        } else {
            (target as f64 / ticks as f64 * (0.5 + onset.min(2.0) * 0.5)).min(1.0)
        };
        if rng.unit() >= probability {
            continue;
        }
        let time = grid.start_ms.saturating_add(
            (tick as f64 * grid.beat_length_ms / f64::from(grid.subdivision)).round() as i64,
        );
        let density = objects
            .iter()
            .filter(|n| {
                n.time >= time.saturating_sub(grid.beat_length_ms.round() as i64) && n.time <= time
            })
            .count();
        if density >= constraints.max_notes_per_beat {
            repaired += 1;
            continue;
        }
        let previous_column = objects.last().map(|o| o.column);
        let mut candidates: Vec<usize> = (0..usize::from(constraints.keys))
            .filter(|&column| {
                previous_column != Some(column as u8)
                    && !objects
                        .iter()
                        .any(|object| object.time == time && object.column as usize == column)
                    && !objects.iter().any(|object| {
                        object.column as usize == column && object.is_hold && object.end_time > time
                    })
            })
            .collect();
        if candidates.is_empty() {
            repaired += 1;
            continue;
        }
        candidates.sort_by_key(|&column| load[column]);
        let least_load = load[candidates[0]];
        candidates.retain(|&column| load[column] == least_load);
        let left_columns = usize::from(constraints.keys).div_ceil(2);
        let left_load = load[..left_columns].iter().sum::<usize>();
        let right_load = load[left_columns..].iter().sum::<usize>();
        if left_load > right_load
            && right_load as f64 / ((left_load + right_load).max(1) as f64)
                < (1.0 - constraints.max_hand_imbalance) / 2.0
        {
            candidates.retain(|&column| column >= left_columns);
        } else if right_load > left_load
            && left_load as f64 / ((left_load + right_load).max(1) as f64)
                < (1.0 - constraints.max_hand_imbalance) / 2.0
        {
            candidates.retain(|&column| column < left_columns);
        }
        if candidates.is_empty() {
            candidates = (0..usize::from(constraints.keys))
                .filter(|&c| {
                    previous_column != Some(c as u8)
                        && !objects
                            .iter()
                            .any(|object| object.time == time && object.column as usize == c)
                })
                .collect();
        }
        if candidates.is_empty() {
            repaired += 1;
            continue;
        }
        let col = candidates[rng.index(candidates.len())];
        let hold = constraints.hold_probability > 0.0
            && rng.unit() < constraints.hold_probability
            && constraints.hold_beats > 0.0;
        let chart_end = grid
            .start_ms
            .saturating_add((grid.beats as f64 * grid.beat_length_ms).round() as i64);
        let end_time = if hold {
            time.saturating_add((grid.beat_length_ms * constraints.hold_beats).round() as i64)
                .min(chart_end.max(time))
        } else {
            time
        };
        objects.push(HitObject {
            time,
            end_time,
            column: col as u8,
            is_hold: hold,
        });
        load[col] += 1;
    }
    objects.sort_by_key(|o| (o.time, o.column));
    // Keep a rolling peak bound on consecutive same-column notes.
    let jack_limit = (objects.len() as f64 * constraints.max_jack_ratio).floor() as usize;
    let mut jacks = 0usize;
    for i in 1..objects.len() {
        if objects[i].column == objects[i - 1].column {
            jacks += 1;
            if jacks > jack_limit {
                if let Some(column) = (0..constraints.keys).find(|column| {
                    *column != objects[i - 1].column
                        && !objects.iter().any(|object| {
                            object.column == *column
                                && object.is_hold
                                && object.end_time > objects[i].time
                        })
                }) {
                    objects[i].column = column;
                    jacks = jacks.saturating_sub(1);
                    repaired += 1;
                }
            }
        }
    }
    let mut left = 0usize;
    let mut right = 0usize;
    for (i, object) in objects.iter().enumerate() {
        if usize::from(object.column) < usize::from(constraints.keys).div_ceil(2) {
            left += 1;
        } else {
            right += 1;
        }
        if i > 0 && objects[i - 1].time == object.time && objects[i - 1].column == object.column {
            repaired += 1;
        }
    }
    let total = left + right;
    let balance = if total == 0 {
        [0.5, 0.5]
    } else {
        [left as f64 / total as f64, right as f64 / total as f64]
    };
    let chart = Chart {
        version: 14,
        keys: constraints.keys,
        metadata: Metadata {
            title: "Generated".into(),
            artist: "".into(),
            creator: "ManiaForge".into(),
            version: format!("seed-{}", constraints.seed),
            source: "".into(),
        },
        timing_points: vec![TimingPoint {
            time: grid.start_ms as f64,
            beat_length: grid.beat_length_ms,
            uninherited: true,
        }],
        hit_objects: objects,
        warnings: vec![],
    };
    let density_profile: Vec<DensitySample> = (0..grid.beats)
        .map(|beat| {
            let start = grid
                .start_ms
                .saturating_add((beat as f64 * grid.beat_length_ms).round() as i64);
            let end = start.saturating_add(grid.beat_length_ms.round() as i64);
            DensitySample {
                beat,
                notes: chart
                    .hit_objects
                    .iter()
                    .filter(|o| o.time >= start && o.time < end)
                    .count(),
            }
        })
        .collect();
    let max_density = chart
        .hit_objects
        .iter()
        .map(|o| {
            chart
                .hit_objects
                .iter()
                .filter(|n| {
                    n.time >= o.time
                        && n.time < o.time.saturating_add(grid.beat_length_ms.round() as i64)
                })
                .count()
        })
        .max()
        .unwrap_or(0);
    Ok((
        chart.clone(),
        GenerationReport {
            seed: constraints.seed,
            notes: chart.hit_objects.len(),
            repaired,
            hand_balance: balance,
            max_density,
            violations: analyze_constraints(&chart, constraints, grid.beat_length_ms),
            density_profile,
            provenance: GenerationProvenance {
                algorithm: "seeded-lane-balance-v1".into(),
                schema_version: 1,
                input_onsets: grid.onset_strength.len(),
                seed: constraints.seed,
            },
            pattern_targets: vec![],
        },
    ))
}

/// Places explicit onset events on the nearest subdivision before applying the
/// seeded lane allocator and chart constraints.
pub fn generate_from_onsets(
    grid: &BeatGrid,
    onsets: &[OnsetCandidate],
    constraints: &Constraints,
) -> Result<(Chart, GenerationReport), String> {
    if onsets
        .iter()
        .any(|onset| !onset.strength.is_finite() || onset.strength < 0.0)
    {
        return Err("onset strengths must be finite and nonnegative".into());
    }
    let tick_count = grid.beats.saturating_mul(usize::from(grid.subdivision));
    let mut strengths = vec![0.0_f64; tick_count];
    if !grid.beat_length_ms.is_finite() || grid.beat_length_ms <= 0.0 || grid.subdivision == 0 {
        return Err("beat grid needs positive finite timing and subdivision".into());
    }
    for onset in onsets {
        let relative = (onset.time_ms as f64 - grid.start_ms as f64) / grid.beat_length_ms
            * f64::from(grid.subdivision);
        let tick = relative.round();
        if tick >= 0.0 && tick < tick_count as f64 {
            let strength = &mut strengths[tick as usize];
            *strength = strength.max(onset.strength);
        }
    }
    let mut adjusted = grid.clone();
    adjusted.onset_strength = strengths;
    let (chart, mut report) = generate(&adjusted, constraints)?;
    report.provenance.input_onsets = onsets.len();
    Ok((chart, report))
}

/// Serializes a generated chart in the workspace's JSON chart schema.
pub fn chart_json(chart: &Chart) -> Result<String, String> {
    serde_json::to_string_pretty(chart).map_err(|error| error.to_string())
}

/// Serializes a generation report as JSON for reproducible batch workflows.
pub fn report_json(report: &GenerationReport) -> Result<String, String> {
    serde_json::to_string_pretty(report).map_err(|error| error.to_string())
}

/// Serializes a chart as an osu!mania .osu file.
pub fn chart_osu(chart: &Chart) -> String {
    mania_parser::serialize(chart)
}

pub fn validate_and_repair(chart: &mut Chart) -> usize {
    chart.hit_objects.retain_mut(|o| {
        if o.column >= chart.keys {
            return false;
        }
        if o.is_hold && o.end_time < o.time {
            return false;
        }
        true
    });
    chart.hit_objects.sort_by_key(|o| (o.time, o.column));
    let before = chart.hit_objects.len();
    chart
        .hit_objects
        .dedup_by(|a, b| a.time == b.time && a.column == b.column);
    before - chart.hit_objects.len()
}

/// Recomputes auditable hard-constraint violations and density against a chart.
pub fn analyze_constraints(
    chart: &Chart,
    constraints: &Constraints,
    beat_ms: f64,
) -> Vec<ConstraintViolation> {
    let mut violations = Vec::new();
    let invalid_lanes = chart
        .hit_objects
        .iter()
        .filter(|o| o.column >= chart.keys)
        .count();
    if invalid_lanes > 0 {
        violations.push(ConstraintViolation {
            code: "lane_out_of_range".into(),
            message: "notes use a lane outside the chart key count".into(),
            count: invalid_lanes,
        });
    }
    let bad_timing = chart
        .hit_objects
        .iter()
        .filter(|o| o.end_time < o.time)
        .count()
        + chart
            .hit_objects
            .windows(2)
            .filter(|w| w[0].time > w[1].time)
            .count();
    if bad_timing > 0 {
        violations.push(ConstraintViolation {
            code: "invalid_timing".into(),
            message: "notes are not time ordered or a hold ends before it starts".into(),
            count: bad_timing,
        });
    }
    if beat_ms.is_finite() && beat_ms > 0.0 {
        let max_density = chart
            .hit_objects
            .iter()
            .map(|o| {
                chart
                    .hit_objects
                    .iter()
                    .filter(|n| n.time >= o.time && (n.time as f64) < o.time as f64 + beat_ms)
                    .count()
            })
            .max()
            .unwrap_or(0);
        if max_density > constraints.max_notes_per_beat {
            violations.push(ConstraintViolation {
                code: "density_exceeded".into(),
                message: "a beat-length window exceeds the maximum note density".into(),
                count: max_density,
            });
        }
    }
    let hold_violations = chart
        .hit_objects
        .iter()
        .filter(|o| {
            o.is_hold
                && (o.end_time <= o.time
                    || o.end_time as f64 - o.time as f64 > beat_ms * constraints.hold_beats + 1.0)
        })
        .count();
    if hold_violations > 0 {
        violations.push(ConstraintViolation {
            code: "hold_constraint".into(),
            message: "hold duration is zero or exceeds the configured maximum".into(),
            count: hold_violations,
        });
    }
    violations
}

/// Converts osu!mania text to a chart and reports unsupported hit-object event lines.
pub fn convert_osu(input: &str, policy: UnsupportedPolicy) -> Result<ConversionReport, String> {
    let mut unsupported = Vec::new();
    let mut filtered_input = String::with_capacity(input.len());
    let mut in_hit_objects = false;
    for line in input.lines() {
        if line.trim() == "[HitObjects]" {
            in_hit_objects = true;
        } else if line.trim().starts_with('[') {
            in_hit_objects = false;
        }
        let is_unsupported = in_hit_objects
            && !line.trim().is_empty()
            && line
                .split(',')
                .nth(3)
                .and_then(|kind| kind.parse::<u16>().ok())
                .is_some_and(|kind| kind & (1 | 128) == 0);
        if is_unsupported {
            unsupported.push(line.to_owned());
        } else {
            filtered_input.push_str(line);
            filtered_input.push('\n');
        }
    }
    if !unsupported.is_empty() && matches!(policy, UnsupportedPolicy::Reject) {
        return Err(format!(
            "{} unsupported non-note event(s)",
            unsupported.len()
        ));
    }
    let report = mania_parser::parse_report(&filtered_input);
    let parsed = report.chart.ok_or_else(|| {
        report
            .diagnostics
            .first()
            .map(|diagnostic| diagnostic.message.clone())
            .unwrap_or_else(|| "osu!mania input could not be parsed".to_owned())
    })?;
    let parse_errors: Vec<_> = report
        .diagnostics
        .into_iter()
        .filter(|diagnostic| {
            diagnostic.code != DiagnosticCode::UnsupportedObject
                && diagnostic.code != DiagnosticCode::UnsupportedMode
        })
        .collect();
    if !parse_errors.is_empty() {
        return Err(format!("{} parser diagnostic(s)", parse_errors.len()));
    }
    Ok(ConversionReport {
        chart: parsed,
        dropped_events: unsupported,
    })
}

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E3779B97F4A7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58476D1CE4E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D049BB133111EB);
        z ^ (z >> 31)
    }
    fn unit(&mut self) -> f64 {
        (self.next() >> 11) as f64 / ((1u64 << 53) as f64)
    }
    fn index(&mut self, n: usize) -> usize {
        (self.next() as usize) % n
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn seeded_generation_is_reproducible_and_valid() {
        let grid = BeatGrid {
            start_ms: 0,
            beat_length_ms: 500.0,
            beats: 32,
            subdivision: 4,
            onset_strength: vec![],
        };
        let c = Constraints {
            notes_per_beat: 1.5,
            ..Constraints::default()
        };
        let (a, report) = generate(&grid, &c).unwrap();
        let (b, _) = generate(&grid, &c).unwrap();
        assert_eq!(a, b);
        assert!(a
            .hit_objects
            .windows(2)
            .all(|w| (w[0].time, w[0].column) <= (w[1].time, w[1].column)));
        assert!(a.hit_objects.iter().all(|o| o.column < a.keys));
        assert!(report.violations.is_empty());
    }
    #[test]
    fn conversion_reports_unsupported_spinner_and_preserves_timing_metadata() {
        let source="osu file format v14\n[General]\nMode:3\n[Metadata]\nTitle:Example\nArtist:A\n[Difficulty]\nCircleSize:4\n[TimingPoints]\n0,500,4,2,0,100,1,0\n[HitObjects]\n64,192,0,1,0\n64,192,500,1,0\n64,192,750,8,0";
        let out = convert_osu(source, UnsupportedPolicy::Drop).unwrap();
        assert_eq!(out.dropped_events.len(), 1);
        assert_eq!(out.chart.metadata.title, "Example");
        assert_eq!(out.chart.timing_points.len(), 1);
    }

    #[test]
    fn onset_events_are_seeded_and_export_chart_and_report() {
        let grid = BeatGrid {
            start_ms: 0,
            beat_length_ms: 500.0,
            beats: 8,
            subdivision: 4,
            onset_strength: vec![],
        };
        let onsets = [
            OnsetCandidate {
                time_ms: 0,
                strength: 1.0,
            },
            OnsetCandidate {
                time_ms: 250,
                strength: 2.0,
            },
            OnsetCandidate {
                time_ms: 1000,
                strength: 1.5,
            },
        ];
        let (chart, report) =
            generate_from_onsets(&grid, &onsets, &Constraints::default()).unwrap();
        let (repeat, _) = generate_from_onsets(&grid, &onsets, &Constraints::default()).unwrap();
        assert_eq!(chart, repeat);
        assert_eq!(report.provenance.input_onsets, onsets.len());
        assert_eq!(
            serde_json::from_str::<Chart>(&chart_json(&chart).unwrap()).unwrap(),
            chart
        );
        assert!(report_json(&report)
            .unwrap()
            .contains("seeded-lane-balance-v1"));
        assert!(mania_parser::parse(&chart_osu(&chart)).is_ok());
    }

    #[test]
    fn seeded_patterns_place_chords_and_enforce_spacing_across_adjacent_ticks() {
        let config = GenerationConfig {
            grid: BeatGrid {
                start_ms: 0,
                beat_length_ms: 100.0,
                beats: 4,
                subdivision: 2,
                onset_strength: vec![],
            },
            keys: 4,
            seed: 9,
            target_notes_per_beat: 4.0,
            max_notes_per_beat: 4,
            max_jack_ratio: 1.0,
            max_hand_imbalance: 1.0,
            hold_probability: 0.0,
            hold_beats: 1.0,
            minimum_spacing_ms: 60,
            patterns: vec![PatternPrimitive::Chord],
            pattern_targets: vec![],
        };
        let a = generate_detailed(&config).unwrap();
        let b = generate_detailed(&config).unwrap();
        assert_eq!(a.chart.hit_objects, b.chart.hit_objects);
        assert!(a.diagnostics.iter().any(|d| d.placed == 2));
        let times: Vec<_> = a
            .chart
            .hit_objects
            .iter()
            .map(|o| o.time)
            .collect::<std::collections::BTreeSet<_>>()
            .into_iter()
            .collect();
        assert!(times.windows(2).all(|w| w[1] - w[0] >= 60));
    }

    #[test]
    fn versioned_json_request_is_reproducible_and_structurally_valid() {
        let request = GenerationRequest {
            schema_version: 1,
            config: GenerationConfig {
                grid: BeatGrid {
                    start_ms: -250,
                    beat_length_ms: 500.0,
                    beats: 8,
                    subdivision: 4,
                    onset_strength: vec![],
                },
                keys: 4,
                seed: 77,
                target_notes_per_beat: 1.0,
                max_notes_per_beat: 3,
                max_jack_ratio: 0.5,
                max_hand_imbalance: 0.5,
                hold_probability: 0.0,
                hold_beats: 1.0,
                minimum_spacing_ms: 0,
                patterns: vec![PatternPrimitive::Single],
                pattern_targets: vec![],
            },
        };
        let first = request.generate().unwrap();
        let second = request.generate().unwrap();
        assert_eq!(
            serde_json::to_vec(&first).unwrap(),
            serde_json::to_vec(&second).unwrap()
        );
        assert!(mania_validation::validate(
            &first.chart,
            &mania_validation::ValidationConfig::default()
        )
        .findings
        .is_empty());
        assert_eq!(
            serde_json::from_str::<GenerationRequest>(&serde_json::to_string(&request).unwrap())
                .unwrap(),
            request
        );
    }

    #[test]
    fn rejects_invalid_grid_and_reports_relaxed_pattern_target() {
        let mut config = GenerationConfig {
            grid: BeatGrid {
                start_ms: 0,
                beat_length_ms: 500.0,
                beats: 4,
                subdivision: 2,
                onset_strength: vec![],
            },
            keys: 1,
            seed: 1,
            target_notes_per_beat: 2.0,
            max_notes_per_beat: 2,
            max_jack_ratio: 1.0,
            max_hand_imbalance: 1.0,
            hold_probability: 0.0,
            hold_beats: 1.0,
            minimum_spacing_ms: 0,
            patterns: vec![PatternPrimitive::Chord],
            pattern_targets: vec![
                PatternTarget {
                    pattern: PatternPrimitive::Single,
                    proportion: 0.5,
                    weight: 2.0,
                },
                PatternTarget {
                    pattern: PatternPrimitive::Chord,
                    proportion: 0.5,
                    weight: 1.0,
                },
            ],
        };
        let result = generate_detailed(&config).unwrap();
        assert!(result
            .report
            .violations
            .iter()
            .any(|v| v.code == "target_density_unmet"));
        assert!(result.report.pattern_targets[0].unmet);
        assert!(result.report.pattern_targets[0].relaxed);
        assert!(result.report.pattern_targets[1].relaxed);
        config.grid.subdivision = 0;
        assert!(config.validate().is_err());
        let request = GenerationRequest {
            schema_version: 2,
            config,
        };
        assert!(request.generate().is_err());
    }
}
