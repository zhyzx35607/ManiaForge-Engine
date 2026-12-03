use mania_parser::{Chart, HitObject, Metadata, TimingPoint};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet};

/// Evidence-driven generation input. Times are absolute milliseconds.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct EvidenceRequest {
    pub schema_version: u8,
    pub seed: u64,
    pub key_count: u8,
    pub subdivisions_per_beat: u16,
    pub minimum_spacing_ms: u32,
    pub max_notes_per_beat: usize,
    /// Minimum desired notes per beat. Zero leaves the generator as a cap-only filter.
    #[serde(default)]
    pub target_notes_per_beat: usize,
    /// Per-beat minimum target overrides the global target when present.
    #[serde(default)]
    pub density_target_envelope: Vec<usize>,
    /// Maximum notes sharing one timestamp. Zero defaults to the key count.
    #[serde(default)]
    pub max_simultaneous_notes: usize,
    /// Optional density cap for each consecutive beat. When absent, `max_notes_per_beat` applies.
    #[serde(default)]
    pub density_envelope: Vec<usize>,
    /// Probability that an accepted event shares a timestamp with the preceding event.
    #[serde(default)]
    pub chord_probability: f64,
    pub hold_probability: f64,
    pub hold_beats: f64,
    #[serde(default)]
    pub max_lane_repetitions: usize,
    #[serde(default)]
    pub max_hand_transition: Option<u8>,
    /// Maximum absolute left/right note-count difference. None disables this heuristic.
    #[serde(default)]
    pub hand_balance_tolerance: Option<usize>,
    pub onsets: Vec<OnsetEvidence>,
    pub tempo: TempoEvidence,
    pub timing: Vec<TimingEvidence>,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq)]
pub struct OnsetEvidence {
    pub time_ms: f64,
    pub strength: f64,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq)]
pub struct TempoEvidence {
    pub bpm: f64,
    pub confidence: f64,
}

/// Optional explicit chart bounds and timing offset. Empty timing uses onset bounds.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq)]
pub struct TimingEvidence {
    pub start_ms: f64,
    pub end_ms: f64,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct EventProvenance {
    pub onset_index: usize,
    pub input_time_ms: f64,
    pub snapped_time_ms: i64,
    pub strength: f64,
    pub lane: u8,
    pub hold: bool,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct RejectionDiagnostics {
    pub outside_timing: usize,
    pub off_grid: usize,
    pub density: usize,
    pub minimum_spacing: usize,
    pub occupied_lane: usize,
    pub chord_limit: usize,
    pub hand_transition: usize,
    pub lane_repetition: usize,
    pub hand_balance: usize,
    pub simultaneous_notes: usize,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct GenerationMetrics {
    pub candidate_count: usize,
    pub accepted_count: usize,
    pub rejected_count: usize,
    pub hold_count: usize,
    pub chord_count: usize,
    pub output_bytes: usize,
    pub lane_utilization: Vec<usize>,
    pub peak_notes_per_beat: usize,
    pub hand_balance: [usize; 2],
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct CandidateOutput {
    pub schema_version: u8,
    pub algorithm: String,
    pub seed: u64,
    pub chart: Chart,
    pub provenance: Vec<EventProvenance>,
    pub rejections: RejectionDiagnostics,
    pub metrics: GenerationMetrics,
    pub validation: ConstraintReport,
    #[serde(default)]
    pub pattern_evidence: PatternEvidenceReport,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct ConstraintReport {
    pub violations: Vec<ConstraintViolation>,
    pub hand_balance: [usize; 2],
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct ConstraintViolation {
    pub kind: String,
    pub event_index: usize,
    pub span_start_ms: i64,
    pub span_end_ms: i64,
    pub message: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct PatternEvidenceReport {
    pub sections: Vec<PatternEvidence>,
    pub summary: BTreeMap<String, usize>,
    pub unavailable_reason: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct PatternEvidence {
    pub pattern: String,
    pub start_ms: i64,
    pub end_ms: i64,
    pub event_count: usize,
    pub confidence: f64,
    pub rule: String,
    pub supporting_features: Vec<String>,
}

/// Generate deterministic candidates by snapping onset evidence to the supplied beat grid.
pub fn generate_candidates(request: &EvidenceRequest) -> Result<CandidateOutput, GenerationError> {
    if request.schema_version != 1
        || !(1..=18).contains(&request.key_count)
        || request.subdivisions_per_beat == 0
        || request.max_notes_per_beat == 0
        || request.target_notes_per_beat > request.max_notes_per_beat
        || request.max_simultaneous_notes > usize::from(request.key_count)
        || request
            .density_envelope
            .iter()
            .any(|cap| *cap > request.max_notes_per_beat)
        || request
            .density_target_envelope
            .iter()
            .any(|target| *target > request.max_notes_per_beat)
        || request
            .density_target_envelope
            .iter()
            .zip(&request.density_envelope)
            .any(|(target, cap)| target > cap)
        || !request.hold_probability.is_finite()
        || !(0.0..=1.0).contains(&request.hold_probability)
        || !request.hold_beats.is_finite()
        || request.hold_beats < 0.0
        || !request.tempo.bpm.is_finite()
        || !(1.0..=1000.0).contains(&request.tempo.bpm)
        || !request.tempo.confidence.is_finite()
        || !(0.0..=1.0).contains(&request.tempo.confidence)
        || !request.chord_probability.is_finite()
        || !(0.0..=1.0).contains(&request.chord_probability)
    {
        return Err(GenerationError::InvalidSpec(
            "invalid evidence generation settings".into(),
        ));
    }
    if request
        .onsets
        .iter()
        .any(|o| !o.time_ms.is_finite() || !o.strength.is_finite() || o.strength < 0.0)
    {
        return Err(GenerationError::InvalidSpec(
            "onset times and strengths must be finite; strengths must be nonnegative".into(),
        ));
    }
    let beat_ms = 60_000.0 / request.tempo.bpm;
    let (start, end) = if let Some(t) = request.timing.first() {
        if !t.start_ms.is_finite()
            || !t.end_ms.is_finite()
            || t.end_ms <= t.start_ms
            || request
                .timing
                .iter()
                .any(|p| !p.start_ms.is_finite() || !p.end_ms.is_finite() || p.end_ms <= p.start_ms)
        {
            return Err(GenerationError::InvalidSpec(
                "timing bounds must be finite and increasing".into(),
            ));
        }
        (t.start_ms, t.end_ms)
    } else {
        let lo = request
            .onsets
            .iter()
            .map(|o| o.time_ms)
            .fold(f64::INFINITY, f64::min);
        let hi = request
            .onsets
            .iter()
            .map(|o| o.time_ms)
            .fold(f64::NEG_INFINITY, f64::max);
        if !lo.is_finite() {
            return Err(GenerationError::InvalidSpec(
                "onsets or explicit timing bounds are required".into(),
            ));
        }
        (lo, hi + beat_ms)
    };
    if !start.is_finite()
        || !end.is_finite()
        || start < i64::MIN as f64
        || end > i64::MAX as f64
        || end <= start
    {
        return Err(GenerationError::InvalidSpec(
            "timing bounds exceed the supported millisecond range".into(),
        ));
    }
    let beat_count = ((end - start) / beat_ms).ceil() as usize;
    if request.density_envelope.len() > beat_count
        || request.density_target_envelope.len() > beat_count
    {
        return Err(GenerationError::InvalidSpec(format!(
            "density envelopes contain more beats than the {beat_count}-beat chart"
        )));
    }
    if (0..beat_count).any(|beat| {
        let target = request
            .density_target_envelope
            .get(beat)
            .copied()
            .unwrap_or(request.target_notes_per_beat);
        let cap = request
            .density_envelope
            .get(beat)
            .copied()
            .unwrap_or(request.max_notes_per_beat);
        target > cap
    }) {
        return Err(GenerationError::InvalidSpec(
            "a per-beat density target exceeds its configured density cap".into(),
        ));
    }
    let tick_ms = beat_ms / f64::from(request.subdivisions_per_beat);
    let mut ordered: Vec<(usize, OnsetEvidence)> =
        request.onsets.iter().copied().enumerate().collect();
    ordered.sort_by(|a, b| a.1.time_ms.total_cmp(&b.1.time_ms).then(a.0.cmp(&b.0)));
    let mut output_events = Vec::new();
    let mut provenance = Vec::new();
    let mut diagnostics = RejectionDiagnostics::default();
    let mut beat_loads = std::collections::HashMap::<i64, usize>::new();
    let mut lane_available = vec![i64::MIN; usize::from(request.key_count)];
    let mut lane_counts = vec![0usize; usize::from(request.key_count)];
    let mut prior_lane: Option<u8> = None;
    let mut prior_time: Option<i64> = None;
    let mut hand_load = [0usize; 2];
    let mut last_assigned_lane: Option<u8> = None;
    let mut last_run = 0usize;
    let mut timestamp_loads = std::collections::HashMap::<i64, usize>::new();
    let mut timestamp_max_lane = std::collections::HashMap::<i64, u8>::new();
    let mut occupied_lanes = HashSet::<(i64, u8)>::new();
    let simultaneous_limit = if request.max_simultaneous_notes == 0 {
        usize::from(request.key_count)
    } else {
        request.max_simultaneous_notes
    };
    let mut rng = Rng(request.seed);
    for (index, onset) in ordered {
        if onset.time_ms < start || onset.time_ms >= end {
            diagnostics.outside_timing += 1;
            continue;
        }
        let relative = (onset.time_ms - start) / tick_ms;
        let tick = relative.round();
        if (relative - tick).abs() > 0.45 {
            diagnostics.off_grid += 1;
            continue;
        }
        let snapped_f = start + tick * tick_ms;
        if snapped_f < start
            || snapped_f >= end
            || snapped_f < i64::MIN as f64
            || snapped_f > i64::MAX as f64
        {
            diagnostics.outside_timing += 1;
            continue;
        }
        let time = snapped_f.round() as i64;
        let beat = ((snapped_f - start) / beat_ms).floor() as i64;
        let load = beat_loads.entry(beat).or_default();
        let beat_limit = request
            .density_envelope
            .get(beat.max(0) as usize)
            .copied()
            .unwrap_or(request.max_notes_per_beat);
        if *load >= beat_limit {
            diagnostics.density += 1;
            continue;
        }
        if timestamp_loads.get(&time).copied().unwrap_or_default() >= simultaneous_limit {
            diagnostics.chord_limit += 1;
            continue;
        }
        let mut lanes = (0..request.key_count).collect::<Vec<_>>();
        // Randomize first, then stable-sort by lane use and projected hand imbalance.
        for i in (1..lanes.len()).rev() {
            let j = rng.index(i + 1);
            lanes.swap(i, j);
        }
        lanes.sort_by_key(|&lane| {
            let hand = usize::from(lane >= request.key_count.div_ceil(2));
            let balance_cost =
                (hand_load[hand] as isize + 1 - hand_load[1 - hand] as isize).unsigned_abs();
            (lane_counts[usize::from(lane)], balance_cost)
        });
        let same_timestamp = timestamp_loads.get(&time).copied().unwrap_or_default() > 0;
        let lane = match lanes.iter().copied().find(|&lane| {
            !occupied_lanes.contains(&(time, lane))
                && time >= lane_available[usize::from(lane)]
                && (request.max_lane_repetitions == 0
                    || last_assigned_lane != Some(lane)
                    || last_run < request.max_lane_repetitions)
                && request.max_hand_transition.is_none_or(|limit| {
                    prior_time == Some(time)
                        || prior_lane.is_none_or(|previous| previous.abs_diff(lane) <= limit)
                })
        }) {
            Some(lane) => lane,
            None => {
                if lanes.iter().copied().any(|lane| {
                    time >= lane_available[usize::from(lane)]
                        && (request.max_lane_repetitions == 0
                            || last_assigned_lane != Some(lane)
                            || last_run < request.max_lane_repetitions)
                }) {
                    if request.max_hand_transition.is_some() {
                        diagnostics.hand_transition += 1;
                    } else {
                        diagnostics.minimum_spacing += 1;
                    }
                } else {
                    diagnostics.lane_repetition += 1;
                }
                continue;
            }
        };
        let hold = request.hold_probability > 0.0
            && request.hold_beats > 0.0
            && (rng.next() as f64 / u64::MAX as f64) < request.hold_probability;
        let end_time = if hold {
            time.saturating_add((request.hold_beats * beat_ms).round() as i64)
                .min(end.round() as i64)
        } else {
            time
        };
        if hold && end_time <= time {
            diagnostics.occupied_lane += 1;
            continue;
        }
        output_events.push(HitObject {
            time,
            end_time,
            column: lane,
            is_hold: hold,
        });
        provenance.push(EventProvenance {
            onset_index: index,
            input_time_ms: onset.time_ms,
            snapped_time_ms: time,
            strength: onset.strength,
            lane,
            hold,
        });
        *load += 1;
        *timestamp_loads.entry(time).or_default() += 1;
        occupied_lanes.insert((time, lane));
        lane_counts[usize::from(lane)] += 1;
        hand_load[usize::from(lane >= request.key_count.div_ceil(2))] += 1;
        let final_lane = timestamp_max_lane
            .entry(time)
            .and_modify(|current| *current = (*current).max(lane))
            .or_insert(lane);
        prior_lane = Some(*final_lane);
        prior_time = Some(time);
        last_run = if same_timestamp {
            1
        } else if last_assigned_lane == Some(*final_lane) {
            last_run + 1
        } else {
            1
        };
        last_assigned_lane = Some(*final_lane);
        lane_available[usize::from(lane)] =
            end_time.max(time.saturating_add(i64::from(request.minimum_spacing_ms)));
        if request.chord_probability > 0.0
            && (rng.next() as f64 / u64::MAX as f64) < request.chord_probability
        {
            if timestamp_loads.get(&time).copied().unwrap_or_default() >= simultaneous_limit {
                diagnostics.chord_limit += 1;
                continue;
            }
            let mut chord_lanes = (0..request.key_count)
                .filter(|&candidate| {
                    candidate != lane
                        && !occupied_lanes.contains(&(time, candidate))
                        && time >= lane_available[usize::from(candidate)]
                })
                .collect::<Vec<_>>();
            for i in (1..chord_lanes.len()).rev() {
                let j = rng.index(i + 1);
                chord_lanes.swap(i, j);
            }
            chord_lanes.sort_by_key(|&candidate| {
                let hand = usize::from(candidate >= request.key_count.div_ceil(2));
                (
                    (hand_load[hand] as isize + 1 - hand_load[1 - hand] as isize).unsigned_abs(),
                    lane_counts[usize::from(candidate)],
                )
            });
            let chord_lane = chord_lanes.first().copied();
            if let Some(chord_lane) = chord_lane {
                if *load < beat_limit {
                    output_events.push(HitObject {
                        time,
                        end_time: time,
                        column: chord_lane,
                        is_hold: false,
                    });
                    lane_counts[usize::from(chord_lane)] += 1;
                    hand_load[usize::from(chord_lane >= request.key_count.div_ceil(2))] += 1;
                    provenance.push(EventProvenance {
                        onset_index: index,
                        input_time_ms: onset.time_ms,
                        snapped_time_ms: time,
                        strength: onset.strength,
                        lane: chord_lane,
                        hold: false,
                    });
                    occupied_lanes.insert((time, chord_lane));
                    let final_lane = timestamp_max_lane
                        .entry(time)
                        .and_modify(|current| *current = (*current).max(chord_lane))
                        .or_insert(chord_lane);
                    lane_available[usize::from(chord_lane)] =
                        time.saturating_add(i64::from(request.minimum_spacing_ms));
                    last_assigned_lane = Some(*final_lane);
                    prior_lane = Some(*final_lane);
                    prior_time = Some(time);
                    last_run = 1;
                    *load += 1;
                    *timestamp_loads.entry(time).or_default() += 1;
                } else {
                    diagnostics.density += 1;
                }
            } else {
                diagnostics.occupied_lane += 1;
            }
        }
    }
    output_events.sort_by_key(|e| (e.time, e.column));
    provenance.sort_by_key(|p| (p.snapped_time_ms, p.lane));
    let chart = Chart {
        version: 14,
        keys: request.key_count,
        metadata: Metadata {
            title: "Generated Chart".into(),
            artist: String::new(),
            creator: "ManiaForge".into(),
            version: format!("seed-{}", request.seed),
            source: String::new(),
        },
        timing_points: vec![TimingPoint {
            time: start,
            beat_length: beat_ms,
            uninherited: true,
        }],
        hit_objects: output_events,
        warnings: Vec::new(),
    };
    validate_candidates(&chart, start, end, request.key_count)?;
    validate_parser_acceptance(&chart)?;
    let pattern_evidence = pattern_evidence(&chart);
    let mut validation = inspect_constraints_with_transition(
        &chart,
        start,
        end,
        request.key_count,
        request.minimum_spacing_ms,
        request.max_hand_transition,
        request.max_notes_per_beat,
    );
    let sim_limit = simultaneous_limit;
    let mut at_time = std::collections::HashMap::<i64, usize>::new();
    let mut previous_lane = None;
    let mut run = 0usize;
    for (event_index, event) in chart.hit_objects.iter().enumerate() {
        let count = at_time.entry(event.time).or_default();
        *count += 1;
        if *count > sim_limit {
            validation.violations.push(ConstraintViolation {
                kind: "simultaneous_notes".into(),
                event_index,
                span_start_ms: event.time,
                span_end_ms: event.time,
                message: "simultaneous-note limit exceeded".into(),
            });
        }
        run = if previous_lane == Some(event.column) {
            run + 1
        } else {
            1
        };
        previous_lane = Some(event.column);
        if request.max_lane_repetitions > 0 && run > request.max_lane_repetitions {
            validation.violations.push(ConstraintViolation {
                kind: "lane_repetition".into(),
                event_index,
                span_start_ms: event.time,
                span_end_ms: event.time,
                message: "consecutive same-lane repetition limit exceeded".into(),
            });
        }
    }
    let mut counts_by_beat = std::collections::HashMap::<i64, usize>::new();
    for event in &chart.hit_objects {
        *counts_by_beat
            .entry(((event.time as f64 - start) / beat_ms).floor() as i64)
            .or_default() += 1;
    }
    for (beat, target) in request.density_target_envelope.iter().copied().enumerate() {
        let actual = counts_by_beat
            .get(&(beat as i64))
            .copied()
            .unwrap_or_default();
        if actual < target {
            validation.violations.push(ConstraintViolation {
                kind: "density_target".into(),
                event_index: chart.hit_objects.len(),
                span_start_ms: (start + beat as f64 * beat_ms).round() as i64,
                span_end_ms: (start + (beat + 1) as f64 * beat_ms).round() as i64,
                message: format!("beat density {actual} is below target {target}"),
            });
        }
    }
    if request.target_notes_per_beat > 0 {
        let beat_count = ((end - start) / beat_ms).ceil() as usize;
        for beat in 0..beat_count {
            let actual = counts_by_beat
                .get(&(beat as i64))
                .copied()
                .unwrap_or_default();
            if actual < request.target_notes_per_beat {
                validation.violations.push(ConstraintViolation {
                    kind: "density_target".into(),
                    event_index: chart.hit_objects.len(),
                    span_start_ms: (start + beat as f64 * beat_ms).round() as i64,
                    span_end_ms: (start + (beat + 1) as f64 * beat_ms).round() as i64,
                    message: format!(
                        "beat density {actual} is below target {}",
                        request.target_notes_per_beat
                    ),
                });
            }
        }
    }
    if request
        .hand_balance_tolerance
        .is_some_and(|tolerance| hand_load[0].abs_diff(hand_load[1]) > tolerance)
    {
        validation.violations.push(ConstraintViolation {
            kind: "hand_balance".into(),
            event_index: chart.hit_objects.len(),
            span_start_ms: start.round() as i64,
            span_end_ms: end.round() as i64,
            message: "left/right hand balance exceeds configured tolerance".into(),
        });
    }
    validation.hand_balance = hand_load;
    for (beat, target) in request.density_target_envelope.iter().copied().enumerate() {
        if counts_by_beat
            .get(&(beat as i64))
            .copied()
            .unwrap_or_default()
            < target
        {
            diagnostics.density += 1;
        }
    }
    if request.target_notes_per_beat > 0 {
        let beat_count = ((end - start) / beat_ms).ceil() as usize;
        diagnostics.density += (0..beat_count)
            .filter(|beat| {
                counts_by_beat
                    .get(&(*beat as i64))
                    .copied()
                    .unwrap_or_default()
                    < request.target_notes_per_beat
            })
            .count();
    }
    // Count each rejected onset once. Diagnostic categories can overlap (for
    // example, a density-target shortfall and a rejected density candidate).
    let accepted_onsets = provenance
        .iter()
        .map(|event| event.onset_index)
        .collect::<HashSet<_>>()
        .len();
    let rejected_count = request.onsets.len().saturating_sub(accepted_onsets);
    let hold_count = chart
        .hit_objects
        .iter()
        .filter(|event| event.is_hold)
        .count();
    let chord_count = chart
        .hit_objects
        .windows(2)
        .filter(|pair| pair[0].time == pair[1].time)
        .count();
    let accepted_count = chart.hit_objects.len();
    let output_bytes = serde_json::to_vec(&chart)
        .map_err(|error| {
            GenerationError::InvalidChart(format!("chart serialization failed: {error}"))
        })?
        .len();
    let hand_balance = hand_load;
    Ok(CandidateOutput {
        schema_version: 1,
        algorithm: "onset-grid-v1".into(),
        seed: request.seed,
        chart,
        provenance,
        rejections: diagnostics,
        metrics: GenerationMetrics {
            candidate_count: request.onsets.len(),
            accepted_count,
            rejected_count,
            hold_count,
            chord_count,
            output_bytes,
            lane_utilization: lane_counts,
            peak_notes_per_beat: beat_loads.values().copied().max().unwrap_or_default(),
            hand_balance,
        },
        validation,
        pattern_evidence,
    })
}

pub fn validate_candidates(
    chart: &Chart,
    start_ms: f64,
    end_ms: f64,
    key_count: u8,
) -> Result<(), GenerationError> {
    if !start_ms.is_finite() || !end_ms.is_finite() || end_ms <= start_ms || chart.keys != key_count
    {
        return Err(GenerationError::InvalidChart(
            "invalid timing bounds or lane count".into(),
        ));
    }
    let mut previous = None;
    let mut occupied = HashSet::new();
    for event in &chart.hit_objects {
        if event.column >= key_count
            || (event.time as f64) < start_ms
            || (event.time as f64) >= end_ms
            || event.end_time < event.time
            || (event.end_time as f64) > end_ms
        {
            return Err(GenerationError::InvalidChart(
                "event lane or timing is outside bounds".into(),
            ));
        }
        if previous.is_some_and(|p| (event.time, event.column) < p) {
            return Err(GenerationError::InvalidChart(
                "events are not ordered by time and lane".into(),
            ));
        }
        previous = Some((event.time, event.column));
        if !occupied.insert((event.time, event.column)) {
            return Err(GenerationError::InvalidChart("duplicate lane event".into()));
        }
    }
    let mut lane_end = vec![i64::MIN; usize::from(key_count)];
    for event in &chart.hit_objects {
        if event.time < lane_end[usize::from(event.column)] {
            return Err(GenerationError::InvalidChart(
                "overlapping events occupy the same lane".into(),
            ));
        }
        lane_end[usize::from(event.column)] = event.end_time;
    }
    Ok(())
}

pub fn inspect_constraints_with_transition(
    chart: &Chart,
    start_ms: f64,
    end_ms: f64,
    key_count: u8,
    minimum_spacing_ms: u32,
    max_hand_transition: Option<u8>,
    max_notes_per_beat: usize,
) -> ConstraintReport {
    let mut report = ConstraintReport::default();
    let mut last_lane_time = vec![None; usize::from(key_count)];
    let mut lane_end = vec![i64::MIN; usize::from(key_count)];
    let mut previous_lane: Option<u8> = None;
    let mut previous_time: Option<i64> = None;
    let mut beat_loads = std::collections::HashMap::<i64, usize>::new();
    let mut timestamp_loads = std::collections::HashMap::<i64, usize>::new();
    let mut hand_balance = [0usize; 2];
    let beat_ms = chart
        .timing_points
        .first()
        .map_or(0.0, |point| point.beat_length);
    for (event_index, event) in chart.hit_objects.iter().enumerate() {
        if event.column >= key_count
            || (event.time as f64) < start_ms
            || (event.time as f64) >= end_ms
            || event.end_time < event.time
            || (event.end_time as f64) > end_ms
        {
            report.violations.push(ConstraintViolation {
                kind: "bounds".into(),
                event_index,
                span_start_ms: event.time,
                span_end_ms: event.end_time,
                message: "event lane or timing is outside bounds".into(),
            });
            continue;
        }
        let lane = usize::from(event.column);
        if event.time < lane_end[lane] {
            report.violations.push(ConstraintViolation {
                kind: "collision".into(),
                event_index,
                span_start_ms: event.time,
                span_end_ms: event.end_time,
                message: "note begins before the previous hold ends in this lane".into(),
            });
        }
        if let Some(last) = last_lane_time[lane] {
            if event.time.saturating_sub(last) < i64::from(minimum_spacing_ms) {
                report.violations.push(ConstraintViolation {
                    kind: "spacing".into(),
                    event_index,
                    span_start_ms: last,
                    span_end_ms: event.time,
                    message: "minimum lane spacing violated".into(),
                });
            }
        }
        if previous_time != Some(event.time) {
            if let (Some(previous), Some(limit)) = (previous_lane, max_hand_transition) {
                if previous.abs_diff(event.column) > limit {
                    report.violations.push(ConstraintViolation {
                        kind: "hand_transition".into(),
                        event_index,
                        span_start_ms: event.time,
                        span_end_ms: event.time,
                        message: "lane transition exceeds configured hand reach".into(),
                    });
                }
            }
        }
        hand_balance[usize::from(event.column >= key_count.div_ceil(2))] += 1;
        *timestamp_loads.entry(event.time).or_default() += 1;
        if timestamp_loads[&event.time] > usize::from(key_count) {
            report.violations.push(ConstraintViolation {
                kind: "simultaneous_notes".into(),
                event_index,
                span_start_ms: event.time,
                span_end_ms: event.time,
                message: "simultaneous note count exceeds lane capacity".into(),
            });
        }
        if beat_ms > 0.0 {
            let load = beat_loads
                .entry(((event.time as f64 - start_ms) / beat_ms).floor() as i64)
                .or_default();
            *load += 1;
            if *load > max_notes_per_beat {
                report.violations.push(ConstraintViolation {
                    kind: "density".into(),
                    event_index,
                    span_start_ms: event.time,
                    span_end_ms: event.time,
                    message: "per-beat note-density maximum exceeded".into(),
                });
            }
        }
        previous_lane = Some(event.column);
        previous_time = Some(event.time);
        last_lane_time[lane] = Some(event.time);
        lane_end[lane] = event.end_time;
    }
    report.hand_balance = hand_balance;
    report
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct DensityConstraint {
    pub min: usize,
    pub max: usize,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct Motif {
    pub name: String,
    pub steps: Vec<MotifStep>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct MotifStep {
    pub subdivision_tick: u16,
    pub chord_size: u8,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct GenerationSpec {
    pub schema_version: u8,
    pub key_count: u8,
    pub bpm: f64,
    pub start_ms: i64,
    pub duration_beats: u32,
    pub subdivisions_per_beat: u16,
    pub max_chord_size: u8,
    pub density_per_beat: DensityConstraint,
    pub motifs: Vec<Motif>,
    /// Target density in notes per beat. Zero derives the target from difficulty.level.
    #[serde(default)]
    pub target_density: f64,
    #[serde(default)]
    pub difficulty: DifficultyProfile,
    #[serde(default)]
    pub policies: PatternPolicies,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct DifficultyProfile {
    /// When target_density is zero, maps linearly from the density minimum to maximum.
    pub level: f64,
    pub minimum_lane_spacing_ms: u32,
    pub maximum_lane_repetitions: u8,
}
impl Default for DifficultyProfile {
    fn default() -> Self {
        Self {
            level: 5.0,
            minimum_lane_spacing_ms: 0,
            maximum_lane_repetitions: 0,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct PatternPolicies {
    pub chord_probability: f64,
    pub jack_probability: f64,
    pub hand_alternation: bool,
    pub hold_probability: f64,
    pub hold_duration_beats: f64,
    pub maximum_hand_transition: Option<u8>,
}
impl Default for PatternPolicies {
    fn default() -> Self {
        Self {
            chord_probability: 0.0,
            jack_probability: 0.0,
            hand_alternation: false,
            hold_probability: 0.0,
            hold_duration_beats: 1.0,
            maximum_hand_transition: None,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct GenerationRequest {
    pub schema_version: u8,
    pub seed: u64,
    pub spec: GenerationSpec,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct GenerationSummary {
    pub schema_version: u8,
    pub seed: u64,
    pub motif_cycles: u32,
    pub event_count: usize,
    pub density_per_beat: f64,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct GenerationOutput {
    pub schema_version: u8,
    pub chart: Chart,
    pub summary: GenerationSummary,
    #[serde(default)]
    pub report: GenerationReport,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct GenerationReport {
    pub realized_density: f64,
    pub target_density: f64,
    pub difficulty_level: f64,
    pub chord_events: usize,
    pub hold_events: usize,
    pub repeated_lane_transitions: usize,
    pub constraint_deviations: Vec<String>,
    #[serde(default)]
    pub pattern_evidence: PatternEvidenceReport,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum GenerationError {
    InvalidSpec(String),
    Infeasible(String),
    InvalidChart(String),
}

impl std::fmt::Display for GenerationError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::InvalidSpec(message) => write!(f, "invalid specification: {message}"),
            Self::Infeasible(message) => write!(f, "infeasible specification: {message}"),
            Self::InvalidChart(message) => write!(f, "invalid generated chart: {message}"),
        }
    }
}

impl std::error::Error for GenerationError {}

fn validate_parser_acceptance(chart: &Chart) -> Result<(), GenerationError> {
    let serialized = mania_parser::serialize(chart);
    if serialized.len() > mania_parser::MAX_INPUT_BYTES {
        return Err(GenerationError::InvalidChart(format!(
            "serialized chart exceeds the parser's {} byte input limit",
            mania_parser::MAX_INPUT_BYTES
        )));
    }
    let parsed = mania_parser::parse(&serialized).map_err(|error| {
        GenerationError::InvalidChart(format!("parser rejected generated chart: {error}"))
    })?;
    if parsed.keys != chart.keys
        || parsed.timing_points != chart.timing_points
        || parsed.hit_objects != chart.hit_objects
    {
        return Err(GenerationError::InvalidChart(
            "parser round-trip changed generated timing or note events".into(),
        ));
    }
    Ok(())
}

fn pattern_evidence(chart: &Chart) -> PatternEvidenceReport {
    let classified = match mania_pattern_classifier::classify(
        chart,
        &mania_pattern_classifier::Config::default(),
    ) {
        Ok(classified) => classified,
        Err(reason) => {
            return PatternEvidenceReport {
                unavailable_reason: Some(reason.into()),
                ..PatternEvidenceReport::default()
            }
        }
    };
    PatternEvidenceReport {
        sections: classified
            .sections
            .into_iter()
            .map(|section| PatternEvidence {
                pattern: match section.kind {
                    mania_pattern_classifier::PatternKind::Tap => "tap",
                    mania_pattern_classifier::PatternKind::Roll => "roll",
                    mania_pattern_classifier::PatternKind::Jack => "jack",
                    mania_pattern_classifier::PatternKind::ChordStream => "chord-stream",
                    mania_pattern_classifier::PatternKind::HandTransition => "hand-transition",
                    mania_pattern_classifier::PatternKind::HoldTransition => "hold-transition",
                    mania_pattern_classifier::PatternKind::Bracket => "bracket",
                    mania_pattern_classifier::PatternKind::Stair => "stair",
                    mania_pattern_classifier::PatternKind::Mixed => "mixed",
                }
                .into(),
                start_ms: section.start_time,
                end_ms: section.end_time,
                event_count: section.features.event_count,
                confidence: section.features.confidence,
                rule: section.features.rule,
                supporting_features: section
                    .features
                    .feature_evidence
                    .into_iter()
                    .filter(|feature| feature.supports_classification)
                    .map(|feature| feature.feature)
                    .collect(),
            })
            .collect(),
        summary: classified.summary,
        unavailable_reason: None,
    }
}

fn target_density(spec: &GenerationSpec) -> f64 {
    if spec.target_density > 0.0 {
        spec.target_density
    } else {
        let range = (spec.density_per_beat.max - spec.density_per_beat.min) as f64;
        spec.density_per_beat.min as f64 + range * spec.difficulty.level / 10.0
    }
}

fn target_notes_per_beat(spec: &GenerationSpec) -> usize {
    target_density(spec).ceil() as usize
}

impl GenerationSpec {
    pub fn validate(&self) -> Result<(), GenerationError> {
        if self.schema_version != 1 {
            return Err(GenerationError::InvalidSpec(
                "spec schema_version must be 1".into(),
            ));
        }
        if !(1..=18).contains(&self.key_count) {
            return Err(GenerationError::InvalidSpec(
                "key_count must be between 1 and 18".into(),
            ));
        }
        if !self.bpm.is_finite() || !(1.0..=1000.0).contains(&self.bpm) {
            return Err(GenerationError::InvalidSpec(
                "bpm must be finite and between 1 and 1000".into(),
            ));
        }
        if self.duration_beats == 0 || self.subdivisions_per_beat == 0 {
            return Err(GenerationError::InvalidSpec(
                "duration and subdivisions must be positive".into(),
            ));
        }
        if self.duration_beats > 100_000 || self.subdivisions_per_beat > 256 {
            return Err(GenerationError::InvalidSpec(
                "duration is limited to 100000 beats and 256 subdivisions".into(),
            ));
        }
        if !self.difficulty.level.is_finite()
            || !(0.0..=10.0).contains(&self.difficulty.level)
            || !self.target_density.is_finite()
            || self.target_density < 0.0
            || !probability(self.policies.chord_probability)
            || !probability(self.policies.jack_probability)
            || !probability(self.policies.hold_probability)
            || !self.policies.hold_duration_beats.is_finite()
            || !(0.0..=self.duration_beats as f64).contains(&self.policies.hold_duration_beats)
            || self
                .policies
                .maximum_hand_transition
                .is_some_and(|v| v >= self.key_count)
        {
            return Err(GenerationError::InvalidSpec(
                "difficulty, target density, or pattern policy is outside bounds".into(),
            ));
        }
        if self.target_density > 0.0
            && (self.target_density < self.density_per_beat.min as f64
                || self.target_density > self.density_per_beat.max as f64)
        {
            return Err(GenerationError::InvalidSpec(
                "target density must lie inside configured density bounds".into(),
            ));
        }
        if self.max_chord_size == 0 || self.max_chord_size > self.key_count {
            return Err(GenerationError::InvalidSpec(
                "max_chord_size must fit the key count".into(),
            ));
        }
        if self.density_per_beat.min > self.density_per_beat.max
            || self.density_per_beat.max
                > usize::from(self.key_count) * usize::from(self.subdivisions_per_beat)
        {
            return Err(GenerationError::InvalidSpec(
                "per-beat density bounds are inconsistent or exceed grid capacity".into(),
            ));
        }
        if self.motifs.is_empty() || self.motifs.iter().any(|m| m.steps.is_empty()) {
            return Err(GenerationError::InvalidSpec(
                "at least one non-empty motif is required".into(),
            ));
        }
        for motif in &self.motifs {
            if motif.steps.iter().any(|step| {
                step.subdivision_tick >= self.subdivisions_per_beat
                    || step.chord_size == 0
                    || step.chord_size > self.max_chord_size
            }) {
                return Err(GenerationError::InvalidSpec(format!(
                    "motif '{}' has a tick or chord outside configured bounds",
                    motif.name
                )));
            }
        }
        let beat_ms = 60_000.0 / self.bpm;
        let duration_ms = (beat_ms * f64::from(self.duration_beats)).round();
        if !beat_ms.is_finite()
            || !duration_ms.is_finite()
            || duration_ms > i64::MAX as f64
            || self.start_ms.checked_add(duration_ms as i64).is_none()
        {
            return Err(GenerationError::InvalidSpec(
                "chart duration exceeds timestamp range".into(),
            ));
        }
        Ok(())
    }
}

fn probability(value: f64) -> bool {
    value.is_finite() && (0.0..=1.0).contains(&value)
}

pub fn generate(request: &GenerationRequest) -> Result<GenerationOutput, GenerationError> {
    request.spec.validate()?;
    let spec = &request.spec;
    let beat_ms = 60_000.0 / spec.bpm;
    let tick_ms = beat_ms / f64::from(spec.subdivisions_per_beat);
    let mut rng = Rng(request.seed);
    let mut events = Vec::new();
    let mut loads = vec![0usize; usize::from(spec.key_count)];
    let mut lane_at_time = HashSet::new();
    let mut beat_counts = vec![0usize; spec.duration_beats as usize];
    let target_density = target_density(spec);
    let density_target = target_notes_per_beat(spec);
    let mut lane_end = vec![i64::MIN; usize::from(spec.key_count)];
    let mut lane_last = vec![i64::MIN; usize::from(spec.key_count)];
    let mut last_lane: Option<u8> = None;
    let mut lane_run = 0usize;
    let beat_end = spec
        .start_ms
        .saturating_add((f64::from(spec.duration_beats) * beat_ms).round() as i64);
    let mut timestamp_loads = std::collections::HashMap::<i64, usize>::new();
    let mut motif_cycles = 0u32;
    let mut chord_sizes_by_tick = vec![Vec::new(); usize::from(spec.subdivisions_per_beat)];
    for motif in &spec.motifs {
        for step in &motif.steps {
            chord_sizes_by_tick[usize::from(step.subdivision_tick)].push(step.chord_size);
        }
    }

    for beat in 0..spec.duration_beats {
        for subdivision_tick in 0..spec.subdivisions_per_beat {
            if beat_counts[beat as usize] >= density_target {
                break;
            }
            let mut chord_sizes = chord_sizes_by_tick[usize::from(subdivision_tick)].clone();
            if chord_sizes.is_empty() {
                continue;
            }
            for index in (1..chord_sizes.len()).rev() {
                let swap = rng.index(index + 1);
                chord_sizes.swap(index, swap);
            }
            let time = spec.start_ms.saturating_add(
                (f64::from(beat) * beat_ms + f64::from(subdivision_tick) * tick_ms).round() as i64,
            );
            if time >= beat_end || timestamp_loads.contains_key(&time) {
                continue;
            }

            for chord_size in chord_sizes {
                let chord = usize::from(chord_size);
                let current_density = beat_counts[beat as usize];
                if current_density + chord > density_target
                    || current_density + chord > spec.density_per_beat.max
                    || events.len().saturating_add(chord) > 1_000_000
                {
                    continue;
                }

                let mut lanes: Vec<_> = (0..spec.key_count).collect();
                for index in (1..lanes.len()).rev() {
                    let swap = rng.index(index + 1);
                    lanes.swap(index, swap);
                }
                lanes.sort_by_key(|lane| loads[usize::from(*lane)]);
                let mut eligible: Vec<_> = lanes
                    .into_iter()
                    .filter(|lane| {
                        let lane_index = usize::from(*lane);
                        !lane_at_time.contains(&(time, *lane))
                            && time >= lane_end[lane_index]
                            && (lane_last[lane_index] == i64::MIN
                                || time.saturating_sub(lane_last[lane_index])
                                    >= i64::from(spec.difficulty.minimum_lane_spacing_ms))
                    })
                    .collect();

                let mut chosen = Vec::with_capacity(chord);
                let requests_jack = last_lane.is_some()
                    && rng.next() as f64 / (u64::MAX as f64) < spec.policies.jack_probability;
                if requests_jack {
                    if let Some(lane) = last_lane {
                        if let Some(index) = eligible.iter().position(|item| *item == lane) {
                            chosen.push(eligible.remove(index));
                        }
                    }
                }
                for lane in eligible {
                    if chosen.len() == chord {
                        break;
                    }
                    if !chosen.contains(&lane) {
                        chosen.push(lane);
                    }
                }
                if chosen.len() != chord {
                    continue;
                }
                chosen.sort_unstable();

                let first_lane = chosen[0];
                let violates_hand_alternation = spec.policies.hand_alternation
                    && last_lane.is_some_and(|previous| {
                        usize::from(previous >= spec.key_count.div_ceil(2))
                            == usize::from(first_lane >= spec.key_count.div_ceil(2))
                    });
                let violates_hand_transition =
                    spec.policies.maximum_hand_transition.is_some_and(|limit| {
                        last_lane.is_some_and(|previous| previous.abs_diff(first_lane) > limit)
                    });
                let violates_lane_repetition = spec.difficulty.maximum_lane_repetitions > 0
                    && last_lane == Some(first_lane)
                    && lane_run >= usize::from(spec.difficulty.maximum_lane_repetitions);
                if violates_hand_alternation || violates_hand_transition || violates_lane_repetition
                {
                    continue;
                }

                let make_hold = spec.policies.hold_duration_beats > 0.0
                    && spec.policies.hold_probability > 0.0
                    && rng.next() as f64 / (u64::MAX as f64) < spec.policies.hold_probability;
                let hold_end = if make_hold {
                    time.saturating_add(
                        (spec.policies.hold_duration_beats * beat_ms).round() as i64,
                    )
                    .min(beat_end)
                } else {
                    time
                };
                if make_hold && hold_end <= time {
                    continue;
                }

                for lane in chosen {
                    lane_at_time.insert((time, lane));
                    loads[usize::from(lane)] += 1;
                    events.push(HitObject {
                        time,
                        end_time: if make_hold { hold_end } else { time },
                        column: lane,
                        is_hold: make_hold,
                    });
                    lane_last[usize::from(lane)] = time;
                    lane_end[usize::from(lane)] = if make_hold { hold_end } else { time };
                    lane_run = if last_lane == Some(lane) {
                        lane_run + 1
                    } else {
                        1
                    };
                    last_lane = Some(lane);
                }
                *timestamp_loads.entry(time).or_default() += chord;
                beat_counts[beat as usize] += chord;
                motif_cycles = motif_cycles.saturating_add(1);
                break;
            }
        }
        if beat_counts[beat as usize] < density_target {
            return Err(GenerationError::Infeasible(format!(
                "beat {beat} cannot reach target density {density_target} from {} notes; add compatible motif subdivisions or relax lane spacing, hold, hand-transition, repetition, or chord limits",
                beat_counts[beat as usize]
            )));
        }
    }
    events.sort_by_key(|event| (event.time, event.column));
    let chart = Chart {
        version: 14,
        keys: spec.key_count,
        metadata: Metadata {
            title: "Generated Chart".into(),
            artist: String::new(),
            creator: "ManiaForge".into(),
            version: format!("seed-{}", request.seed),
            source: String::new(),
        },
        timing_points: vec![TimingPoint {
            time: spec.start_ms as f64,
            beat_length: beat_ms,
            uninherited: true,
        }],
        hit_objects: events,
        warnings: Vec::new(),
    };
    validate_chart(&chart, spec)?;
    validate_parser_acceptance(&chart)?;
    let event_count = chart.hit_objects.len();
    let mut notes_by_time = std::collections::HashMap::<i64, usize>::new();
    for event in &chart.hit_objects {
        *notes_by_time.entry(event.time).or_default() += 1;
    }
    let chord_events = notes_by_time.values().filter(|count| **count > 1).count();
    let hold_events = chart
        .hit_objects
        .iter()
        .filter(|event| event.is_hold)
        .count();
    let repeated_lane_transitions = chart
        .hit_objects
        .windows(2)
        .filter(|pair| pair[0].column == pair[1].column)
        .count();
    let mut constraint_deviations = Vec::new();
    if (event_count as f64 / f64::from(spec.duration_beats) - target_density).abs() > 1e-9 {
        constraint_deviations.push(format!(
            "realized average density differs from target {target_density:.3}"
        ));
    }
    let pattern_evidence = pattern_evidence(&chart);
    Ok(GenerationOutput {
        schema_version: 1,
        chart,
        summary: GenerationSummary {
            schema_version: 1,
            seed: request.seed,
            motif_cycles,
            event_count,
            density_per_beat: event_count as f64 / f64::from(spec.duration_beats),
        },
        report: GenerationReport {
            realized_density: event_count as f64 / f64::from(spec.duration_beats),
            target_density,
            difficulty_level: spec.difficulty.level,
            chord_events,
            hold_events,
            repeated_lane_transitions,
            constraint_deviations,
            pattern_evidence,
        },
    })
}

pub fn validate_chart(chart: &Chart, spec: &GenerationSpec) -> Result<(), GenerationError> {
    if chart.keys != spec.key_count {
        return Err(GenerationError::InvalidChart(
            "chart key count differs from specification".into(),
        ));
    }
    spec.validate()?;
    let end_ms = spec
        .start_ms
        .saturating_add((60_000.0 / spec.bpm * f64::from(spec.duration_beats)).round() as i64);
    let mut seen = HashSet::new();
    let mut counts = vec![0usize; spec.duration_beats as usize];
    let mut previous = None;
    let mut lane_end = vec![i64::MIN; usize::from(chart.keys)];
    let mut lane_last = vec![i64::MIN; usize::from(chart.keys)];
    let mut previous_lane: Option<u8> = None;
    let mut previous_event_time: Option<i64> = None;
    let mut lane_run = 0usize;
    for event in &chart.hit_objects {
        if event.column >= chart.keys {
            return Err(GenerationError::InvalidChart(format!(
                "lane {} is outside key count",
                event.column
            )));
        }
        if event.time < spec.start_ms
            || event.time >= end_ms
            || event.end_time < event.time
            || (!event.is_hold && event.end_time != event.time)
        {
            return Err(GenerationError::InvalidChart(
                "event timing is outside chart bounds or reversed".into(),
            ));
        }
        if let Some(last) = previous {
            if event.time < last {
                return Err(GenerationError::InvalidChart(
                    "events are not ordered by time".into(),
                ));
            }
        }
        previous = Some(event.time);
        lane_run = if previous_lane == Some(event.column) {
            lane_run + 1
        } else {
            1
        };
        if spec.difficulty.maximum_lane_repetitions > 0
            && lane_run > usize::from(spec.difficulty.maximum_lane_repetitions)
        {
            return Err(GenerationError::InvalidChart(format!(
                "lane repetition limit exceeded at event {}",
                event.time
            )));
        }
        let lane = usize::from(event.column);
        if event.time < lane_end[lane] {
            return Err(GenerationError::InvalidChart(format!(
                "lane {} event at {} overlaps the previous hold ending at {}",
                event.column, event.time, lane_end[lane]
            )));
        }
        if event.time.saturating_sub(lane_last[lane])
            < i64::from(spec.difficulty.minimum_lane_spacing_ms)
        {
            return Err(GenerationError::InvalidChart(format!(
                "lane {} violates minimum spacing at {}",
                event.column, event.time
            )));
        }
        let is_new_timestamp = previous_event_time != Some(event.time);
        if spec.policies.hand_alternation
            && is_new_timestamp
            && previous_lane.is_some_and(|last| {
                (last >= chart.keys.div_ceil(2)) == (event.column >= chart.keys.div_ceil(2))
            })
        {
            return Err(GenerationError::InvalidChart(format!(
                "hand alternation violated at event {}",
                event.time
            )));
        }
        if is_new_timestamp
            && spec.policies.maximum_hand_transition.is_some_and(|limit| {
                previous_lane.is_some_and(|last| last.abs_diff(event.column) > limit)
            })
        {
            return Err(GenerationError::InvalidChart(format!(
                "hand transition exceeded at event {}",
                event.time
            )));
        }
        lane_last[lane] = event.time;
        lane_end[lane] = if event.is_hold {
            event.end_time
        } else {
            event.time
        };
        previous_lane = Some(event.column);
        previous_event_time = Some(event.time);
        if event.is_hold
            && (event.end_time <= event.time || (event.end_time as f64) > end_ms as f64)
        {
            return Err(GenerationError::InvalidChart(format!(
                "hold at {} extends outside chart bounds",
                event.time
            )));
        }
        if !seen.insert((event.time, event.column)) {
            return Err(GenerationError::InvalidChart(
                "duplicate event in the same lane and time".into(),
            ));
        }
        let beat_length = 60_000.0 / spec.bpm;
        let tick_length = beat_length / f64::from(spec.subdivisions_per_beat);
        let tick = ((event.time - spec.start_ms) as f64 / tick_length).round();
        let snapped_time = spec
            .start_ms
            .saturating_add((tick * tick_length).round() as i64);
        if snapped_time != event.time
            || tick < 0.0
            || tick >= f64::from(spec.duration_beats) * f64::from(spec.subdivisions_per_beat)
        {
            return Err(GenerationError::InvalidChart(format!(
                "event at {} is outside the configured timing grid",
                event.time
            )));
        }
        let beat = ((event.time - spec.start_ms) as f64 / beat_length).floor() as usize;
        counts[beat] += 1;
        if counts[beat] > spec.density_per_beat.max {
            return Err(GenerationError::InvalidChart(
                "per-beat note-density maximum exceeded".into(),
            ));
        }
    }
    let density_target = target_notes_per_beat(spec);
    if counts.iter().any(|count| *count < density_target) {
        return Err(GenerationError::InvalidChart(
            "per-beat note-density minimum not met".into(),
        ));
    }
    let mut by_time = std::collections::HashMap::<i64, usize>::new();
    for event in &chart.hit_objects {
        let count = by_time.entry(event.time).or_default();
        *count += 1;
        if *count > usize::from(spec.max_chord_size) {
            return Err(GenerationError::InvalidChart(
                "configured chord limit exceeded".into(),
            ));
        }
    }
    Ok(())
}

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e3779b97f4a7c15);
        let mut value = self.0;
        value = (value ^ (value >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
        value = (value ^ (value >> 27)).wrapping_mul(0x94d049bb133111eb);
        value ^ (value >> 31)
    }
    fn index(&mut self, length: usize) -> usize {
        (self.next() % length as u64) as usize
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn request() -> GenerationRequest {
        GenerationRequest {
            schema_version: 1,
            seed: 8128,
            spec: GenerationSpec {
                schema_version: 1,
                key_count: 4,
                bpm: 120.0,
                start_ms: 0,
                duration_beats: 4,
                subdivisions_per_beat: 4,
                max_chord_size: 2,
                density_per_beat: DensityConstraint { min: 1, max: 3 },
                target_density: 1.0,
                difficulty: DifficultyProfile::default(),
                policies: PatternPolicies::default(),
                motifs: vec![Motif {
                    name: "pulse".into(),
                    steps: vec![MotifStep {
                        subdivision_tick: 0,
                        chord_size: 1,
                    }],
                }],
            },
        }
    }

    #[test]
    fn seeded_generation_is_valid_and_canonical() {
        let request = request();
        let first = generate(&request).unwrap();
        let second = generate(&request).unwrap();
        assert_eq!(
            serde_json::to_vec(&first).unwrap(),
            serde_json::to_vec(&second).unwrap()
        );
        validate_chart(&first.chart, &request.spec).unwrap();
        assert_eq!(first.summary.event_count, 4);
        let canonical = mania_chart_convert::CanonicalChart::from_chart(
            first.chart.clone(),
            mania_chart_convert::Format::Json,
            Vec::new(),
        );
        let osu =
            mania_chart_convert::export(&canonical, mania_chart_convert::Format::Osu).unwrap();
        let parsed = mania_chart_convert::import(&osu, mania_chart_convert::Format::Osu).unwrap();
        assert_eq!(parsed.chart.hit_objects, first.chart.hit_objects);
    }

    #[test]
    fn difficulty_target_scales_density_and_classifies_pattern_evidence() {
        let mut request = request();
        request.spec.target_density = 0.0;
        request.spec.motifs[0].steps = (0..3)
            .map(|subdivision_tick| MotifStep {
                subdivision_tick,
                chord_size: 1,
            })
            .collect();
        request.spec.difficulty.level = 0.0;
        let low = generate(&request).unwrap();
        request.spec.difficulty.level = 10.0;
        let high = generate(&request).unwrap();

        assert_eq!(low.report.target_density, 1.0);
        assert_eq!(low.report.realized_density, 1.0);
        assert_eq!(high.report.target_density, 3.0);
        assert_eq!(high.report.realized_density, 3.0);
        assert!(!high.report.pattern_evidence.sections.is_empty());
        assert!(!high.report.pattern_evidence.summary.is_empty());
        assert!(high
            .report
            .pattern_evidence
            .sections
            .iter()
            .all(|section| section.event_count > 0 && section.confidence.is_finite()));
    }

    #[test]
    fn committed_motif_fixture_is_deterministic_parser_accepted_and_grid_aligned() {
        let request: GenerationRequest =
            serde_json::from_str(include_str!("../fixtures/spec.json")).unwrap();
        let first = generate(&request).unwrap();
        let second = generate(&request).unwrap();
        assert_eq!(
            serde_json::to_vec(&first).unwrap(),
            serde_json::to_vec(&second).unwrap()
        );
        assert_eq!(first.chart.hit_objects.len(), 8);
        validate_chart(&first.chart, &request.spec).unwrap();
        let parsed = mania_parser::parse(&mania_parser::serialize(&first.chart)).unwrap();
        assert_eq!(parsed.hit_objects, first.chart.hit_objects);
        assert_eq!(parsed.timing_points, first.chart.timing_points);
        assert!(first.chart.hit_objects.iter().all(|event| {
            event.column < request.spec.key_count && (event.time - request.spec.start_ms) % 125 == 0
        }));

        let impossible: GenerationRequest =
            serde_json::from_str(include_str!("../fixtures/infeasible.json")).unwrap();
        let error = generate(&impossible).unwrap_err().to_string();
        assert!(error.contains("beat 0"));
        assert!(error.contains("relax lane spacing"));
    }

    #[test]
    fn parser_round_trip_preserves_every_supported_key_count() {
        for key_count in 1..=18 {
            let mut request = request();
            request.spec.key_count = key_count;
            request.spec.max_chord_size = key_count.min(2);
            let generated = generate(&request).unwrap();
            let parsed = mania_parser::parse(&mania_parser::serialize(&generated.chart)).unwrap();
            assert_eq!(parsed.keys, key_count);
            assert_eq!(parsed.hit_objects, generated.chart.hit_objects);
        }
    }

    #[test]
    fn reports_unfillable_density() {
        let mut request = request();
        request.spec.density_per_beat.min = 1;
        request.spec.density_per_beat.max = 1;
        request.spec.motifs[0].steps[0].chord_size = 2;
        assert!(matches!(
            generate(&request),
            Err(GenerationError::Infeasible(_))
        ));
    }

    #[test]
    fn profiles_place_holds_and_enforce_lane_constraints() {
        let mut request = request();
        request.spec.difficulty.minimum_lane_spacing_ms = 250;
        request.spec.policies.hold_probability = 1.0;
        request.spec.policies.hold_duration_beats = 1.0;
        let first = generate(&request).unwrap();
        let second = generate(&request).unwrap();
        assert_eq!(
            serde_json::to_vec(&first).unwrap(),
            serde_json::to_vec(&second).unwrap()
        );
        assert!(first.chart.hit_objects.iter().any(|event| event.is_hold));
        validate_chart(&first.chart, &request.spec).unwrap();
    }

    #[test]
    fn maximum_lane_repetitions_is_enforced_during_scheduling() {
        let mut request = request();
        request.spec.difficulty.maximum_lane_repetitions = 1;
        let generated = generate(&request).unwrap();
        validate_chart(&generated.chart, &request.spec).unwrap();
        assert!(generated
            .chart
            .hit_objects
            .windows(2)
            .all(|pair| { pair[0].column != pair[1].column }));
    }

    #[test]
    fn rejects_impossible_profile_and_reports_conflict_span() {
        let mut request = request();
        request.spec.policies.maximum_hand_transition = Some(0);
        request.spec.difficulty.minimum_lane_spacing_ms = 10_000;
        assert!(matches!(
            generate(&request),
            Err(GenerationError::Infeasible(_))
        ));
        let chart = mania_parser::Chart {
            keys: 4,
            timing_points: vec![mania_parser::TimingPoint {
                time: 0.0,
                beat_length: 500.0,
                uninherited: true,
            }],
            hit_objects: vec![
                mania_parser::HitObject {
                    time: 0,
                    end_time: 500,
                    column: 0,
                    is_hold: true,
                },
                mania_parser::HitObject {
                    time: 250,
                    end_time: 250,
                    column: 0,
                    is_hold: false,
                },
            ],
            ..Default::default()
        };
        let report = inspect_constraints_with_transition(&chart, 0.0, 1000.0, 4, 0, None, 4);
        assert_eq!(report.violations[0].kind, "collision");
        assert_eq!(
            (
                report.violations[0].span_start_ms,
                report.violations[0].span_end_ms
            ),
            (250, 250)
        );
    }

    #[test]
    fn evidence_spacing_boundary_matches_requested_interval() {
        let request = EvidenceRequest {
            schema_version: 1,
            seed: 7,
            key_count: 1,
            subdivisions_per_beat: 4,
            minimum_spacing_ms: 125,
            max_notes_per_beat: 4,
            target_notes_per_beat: 0,
            max_simultaneous_notes: 1,
            density_envelope: vec![],
            density_target_envelope: vec![],
            chord_probability: 0.0,
            hold_probability: 0.0,
            hold_beats: 0.0,
            max_lane_repetitions: 0,
            max_hand_transition: None,
            hand_balance_tolerance: None,
            onsets: [0.0, 125.0, 250.0]
                .into_iter()
                .map(|time_ms| OnsetEvidence {
                    time_ms,
                    strength: 1.0,
                })
                .collect(),
            tempo: TempoEvidence {
                bpm: 120.0,
                confidence: 1.0,
            },
            timing: vec![TimingEvidence {
                start_ms: 0.0,
                end_ms: 500.0,
            }],
        };
        let generated = generate_candidates(&request).unwrap();
        assert_eq!(generated.metrics.accepted_count, 3);
        assert!(
            generated.validation.violations.is_empty(),
            "{:?}",
            generated.validation.violations
        );
    }

    #[test]
    fn evidence_candidates_are_seeded_auditable_and_constraint_bounded() {
        let request = EvidenceRequest {
            schema_version: 1,
            seed: 42,
            key_count: 4,
            subdivisions_per_beat: 4,
            minimum_spacing_ms: 80,
            max_notes_per_beat: 2,
            target_notes_per_beat: 0,
            max_simultaneous_notes: 2,
            density_envelope: vec![],
            density_target_envelope: vec![],
            chord_probability: 0.0,
            hold_probability: 0.5,
            hold_beats: 1.0,
            max_lane_repetitions: 2,
            max_hand_transition: Some(2),
            hand_balance_tolerance: None,
            onsets: vec![
                OnsetEvidence {
                    time_ms: 0.0,
                    strength: 1.0,
                },
                OnsetEvidence {
                    time_ms: 125.0,
                    strength: 0.8,
                },
                OnsetEvidence {
                    time_ms: 250.0,
                    strength: 0.7,
                },
                OnsetEvidence {
                    time_ms: 375.0,
                    strength: 0.6,
                },
                OnsetEvidence {
                    time_ms: 500.0,
                    strength: 0.9,
                },
            ],
            tempo: TempoEvidence {
                bpm: 120.0,
                confidence: 0.9,
            },
            timing: vec![TimingEvidence {
                start_ms: 0.0,
                end_ms: 1000.0,
            }],
        };
        let first = generate_candidates(&request).unwrap();
        let second = generate_candidates(&request).unwrap();
        assert_eq!(
            serde_json::to_vec(&first).unwrap(),
            serde_json::to_vec(&second).unwrap()
        );
        validate_candidates(&first.chart, 0.0, 1000.0, 4).unwrap();
        assert_eq!(first.chart.hit_objects.len(), first.provenance.len());
        assert_eq!(first.metrics.rejected_count, 2);
        assert_eq!(first.rejections.density, 2);
        assert_eq!(first.metrics.lane_utilization.iter().sum::<usize>(), 3);
        assert_eq!(first.metrics.peak_notes_per_beat, 2);
        assert_eq!(first.metrics.hand_balance.iter().sum::<usize>(), 3);
        let canonical = mania_chart_convert::CanonicalChart::from_chart(
            first.chart.clone(),
            mania_chart_convert::Format::Json,
            Vec::new(),
        );
        let osu =
            mania_chart_convert::export(&canonical, mania_chart_convert::Format::Osu).unwrap();
        let parsed = mania_chart_convert::import(&osu, mania_chart_convert::Format::Osu).unwrap();
        assert_eq!(parsed.chart.hit_objects, first.chart.hit_objects);
        assert_eq!(parsed.chart.timing_points, first.chart.timing_points);
        let mut chord_limited = request.clone();
        chord_limited.chord_probability = 1.0;
        chord_limited.max_simultaneous_notes = 1;
        let limited = generate_candidates(&chord_limited).unwrap();
        assert_eq!(limited.metrics.chord_count, 0);
        assert!(limited.rejections.chord_limit > 0);
        assert!(first
            .provenance
            .iter()
            .all(|p| p.onset_index < request.onsets.len()));
        assert_eq!(first.seed, request.seed);
        assert!(first.validation.violations.is_empty());
        assert_eq!(first.validation.hand_balance, first.metrics.hand_balance);
    }

    #[test]
    fn committed_onset_fixture_cli_output_is_byte_stable_and_valid() {
        let input = include_str!("../fixtures/onsets.json");
        let request: EvidenceRequest = serde_json::from_str(input).unwrap();
        let first = generate_candidates(&request).unwrap();
        let second = generate_candidates(&request).unwrap();
        let first_bytes = serde_json::to_vec_pretty(&first).unwrap();
        let second_bytes = serde_json::to_vec_pretty(&second).unwrap();
        assert_eq!(first_bytes, second_bytes);
        validate_candidates(
            &first.chart,
            request.timing[0].start_ms,
            request.timing[0].end_ms,
            request.key_count,
        )
        .unwrap();
        assert!(first.validation.violations.is_empty());
        assert_eq!(first.seed, request.seed);
        let beat_ms = 60_000.0 / request.tempo.bpm;
        let mut beat_loads = std::collections::HashMap::<i64, usize>::new();
        let mut timestamp_loads = std::collections::HashMap::<i64, usize>::new();
        let mut lane_available = vec![i64::MIN; usize::from(request.key_count)];
        let mut hand_load = [0usize; 2];
        for event in &first.chart.hit_objects {
            *beat_loads
                .entry((event.time as f64 / beat_ms).floor() as i64)
                .or_default() += 1;
            *timestamp_loads.entry(event.time).or_default() += 1;
            let lane = usize::from(event.column);
            assert!(event.time >= lane_available[lane]);
            lane_available[lane] = event
                .end_time
                .max(event.time + i64::from(request.minimum_spacing_ms));
            hand_load[usize::from(event.column >= request.key_count.div_ceil(2))] += 1;
        }
        for (beat, count) in beat_loads {
            assert!(count <= request.density_envelope[beat as usize]);
        }
        let simultaneous_limit = if request.max_simultaneous_notes == 0 {
            usize::from(request.key_count)
        } else {
            request.max_simultaneous_notes
        };
        assert!(timestamp_loads
            .values()
            .all(|count| *count <= simultaneous_limit));
        assert!(hand_load[0].abs_diff(hand_load[1]) <= request.hand_balance_tolerance.unwrap());
    }

    #[test]
    fn rejects_non_finite_evidence() {
        let mut request = EvidenceRequest {
            schema_version: 1,
            seed: 0,
            key_count: 4,
            subdivisions_per_beat: 4,
            minimum_spacing_ms: 0,
            max_notes_per_beat: 4,
            target_notes_per_beat: 0,
            max_simultaneous_notes: 4,
            density_envelope: vec![],
            density_target_envelope: vec![],
            chord_probability: 0.0,
            hold_probability: 0.0,
            hold_beats: 0.0,
            max_lane_repetitions: 0,
            max_hand_transition: None,
            hand_balance_tolerance: None,
            onsets: vec![OnsetEvidence {
                time_ms: f64::NAN,
                strength: 1.0,
            }],
            tempo: TempoEvidence {
                bpm: 120.0,
                confidence: 1.0,
            },
            timing: vec![],
        };
        assert!(matches!(
            generate_candidates(&request),
            Err(GenerationError::InvalidSpec(_))
        ));
        request.onsets.clear();
        assert!(matches!(
            generate_candidates(&request),
            Err(GenerationError::InvalidSpec(_))
        ));
    }
}
