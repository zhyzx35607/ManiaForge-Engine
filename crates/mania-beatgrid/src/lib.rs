//! Exact beat-grid conversion and bounded repair planning for mania charts.

use mania_parser::Chart;
use serde::{Deserialize, Serialize};
use std::{cmp::Ordering, collections::BTreeMap, fmt};

pub mod cli;
pub mod oracle;

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(try_from = "RationalParts", into = "RationalParts")]
pub struct Rational {
    numerator: i128,
    denominator: i128,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
struct RationalParts {
    numerator: i128,
    denominator: i128,
}

impl From<Rational> for RationalParts {
    fn from(value: Rational) -> Self {
        Self {
            numerator: value.numerator,
            denominator: value.denominator,
        }
    }
}

impl TryFrom<RationalParts> for Rational {
    type Error = String;

    fn try_from(parts: RationalParts) -> Result<Self, Self::Error> {
        Self::new(parts.numerator, parts.denominator).map_err(|error| error.to_string())
    }
}

impl Rational {
    pub const ZERO: Self = Self {
        numerator: 0,
        denominator: 1,
    };

    pub fn new(numerator: i128, denominator: i128) -> Result<Self, BeatGridError> {
        if denominator == 0 {
            return Err(BeatGridError("rational denominator is zero".into()));
        }
        if numerator == 0 {
            return Ok(Self::ZERO);
        }
        let (numerator, denominator) = if denominator < 0 {
            (
                numerator.checked_neg().ok_or_else(overflow_error)?,
                denominator.checked_neg().ok_or_else(overflow_error)?,
            )
        } else {
            (numerator, denominator)
        };
        let divisor = gcd(numerator.unsigned_abs(), denominator as u128);
        let divisor = i128::try_from(divisor).map_err(|_| overflow_error())?;
        Ok(Self {
            numerator: numerator / divisor,
            denominator: denominator / divisor,
        })
    }

    pub fn from_i64(value: i64) -> Self {
        Self {
            numerator: i128::from(value),
            denominator: 1,
        }
    }

    pub fn from_f64(value: f64) -> Result<Self, BeatGridError> {
        if !value.is_finite() {
            return Err(BeatGridError(
                "timestamp or beat length is not finite".into(),
            ));
        }
        if value == 0.0 {
            return Ok(Self::ZERO);
        }
        let bits = value.to_bits();
        let negative = bits >> 63 != 0;
        let exponent_bits = ((bits >> 52) & 0x7ff) as i32;
        let fraction = bits & ((1_u64 << 52) - 1);
        let (mut significand, mut exponent) = if exponent_bits == 0 {
            (fraction, -1022 - 52)
        } else {
            ((1_u64 << 52) | fraction, exponent_bits - 1023 - 52)
        };
        let trailing_zeros = significand.trailing_zeros();
        significand >>= trailing_zeros;
        exponent += trailing_zeros as i32;
        let mut numerator = i128::from(significand);
        if negative {
            numerator = numerator.checked_neg().ok_or_else(overflow_error)?;
        }
        if exponent >= 0 {
            let scale = 1_i128
                .checked_shl(exponent as u32)
                .ok_or_else(overflow_error)?;
            numerator = numerator.checked_mul(scale).ok_or_else(overflow_error)?;
            Self::new(numerator, 1)
        } else {
            let shift = exponent.unsigned_abs();
            let denominator = 1_i128.checked_shl(shift).ok_or_else(overflow_error)?;
            Self::new(numerator, denominator)
        }
    }

    pub fn numerator(self) -> i128 {
        self.numerator
    }

    pub fn denominator(self) -> i128 {
        self.denominator
    }

    pub fn checked_add(self, other: Self) -> Result<Self, BeatGridError> {
        let common = gcd(self.denominator as u128, other.denominator as u128);
        let common = i128::try_from(common).map_err(|_| overflow_error())?;
        let left_scale = other.denominator / common;
        let right_scale = self.denominator / common;
        let numerator = self
            .numerator
            .checked_mul(left_scale)
            .and_then(|left| {
                other
                    .numerator
                    .checked_mul(right_scale)
                    .and_then(|right| left.checked_add(right))
            })
            .ok_or_else(overflow_error)?;
        let denominator = self
            .denominator
            .checked_mul(left_scale)
            .ok_or_else(overflow_error)?;
        Self::new(numerator, denominator)
    }

    pub fn checked_sub(self, other: Self) -> Result<Self, BeatGridError> {
        self.checked_add(Self::new(
            other.numerator.checked_neg().ok_or_else(overflow_error)?,
            other.denominator,
        )?)
    }

    pub fn checked_mul(self, other: Self) -> Result<Self, BeatGridError> {
        let left_cancel = gcd(self.numerator.unsigned_abs(), other.denominator as u128);
        let right_cancel = gcd(other.numerator.unsigned_abs(), self.denominator as u128);
        let left_cancel = i128::try_from(left_cancel).map_err(|_| overflow_error())?;
        let right_cancel = i128::try_from(right_cancel).map_err(|_| overflow_error())?;
        let numerator = (self.numerator / left_cancel)
            .checked_mul(other.numerator / right_cancel)
            .ok_or_else(overflow_error)?;
        let denominator = (self.denominator / right_cancel)
            .checked_mul(other.denominator / left_cancel)
            .ok_or_else(overflow_error)?;
        Self::new(numerator, denominator)
    }

    pub fn checked_div(self, other: Self) -> Result<Self, BeatGridError> {
        if other.numerator == 0 {
            return Err(BeatGridError("division by zero".into()));
        }
        self.checked_mul(Self::new(other.denominator, other.numerator)?)
    }

    pub fn checked_abs(self) -> Result<Self, BeatGridError> {
        Self::new(
            self.numerator.checked_abs().ok_or_else(overflow_error)?,
            self.denominator,
        )
    }

    pub fn floor(self) -> i128 {
        self.numerator.div_euclid(self.denominator)
    }

    pub fn round_to_i64(self) -> Result<i64, BeatGridError> {
        let quotient = self.numerator / self.denominator;
        let remainder = self.numerator % self.denominator;
        let remainder_abs = remainder.unsigned_abs();
        let half = (self.denominator / 2 + self.denominator % 2) as u128;
        let rounded = if remainder_abs >= half {
            quotient
                .checked_add(if self.numerator < 0 { -1 } else { 1 })
                .ok_or_else(overflow_error)?
        } else {
            quotient
        };
        i64::try_from(rounded).map_err(|_| overflow_error())
    }

    pub fn is_integer(self) -> bool {
        self.denominator == 1
    }
}

impl Ord for Rational {
    fn cmp(&self, other: &Self) -> Ordering {
        match (self.numerator.signum(), other.numerator.signum()) {
            (left, right) if left != right => left.cmp(&right),
            (0, 0) => Ordering::Equal,
            (left, right) if left < 0 && right < 0 => compare_positive_fractions(
                other.numerator.unsigned_abs(),
                other.denominator as u128,
                self.numerator.unsigned_abs(),
                self.denominator as u128,
            ),
            _ => compare_positive_fractions(
                self.numerator.unsigned_abs(),
                self.denominator as u128,
                other.numerator.unsigned_abs(),
                other.denominator as u128,
            ),
        }
    }
}

impl PartialOrd for Rational {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

fn compare_positive_fractions(
    mut left_numerator: u128,
    mut left_denominator: u128,
    mut right_numerator: u128,
    mut right_denominator: u128,
) -> Ordering {
    let mut reversed = false;
    loop {
        let left_quotient = left_numerator / left_denominator;
        let right_quotient = right_numerator / right_denominator;
        if left_quotient != right_quotient {
            let order = left_quotient.cmp(&right_quotient);
            return if reversed { order.reverse() } else { order };
        }
        let left_remainder = left_numerator % left_denominator;
        let right_remainder = right_numerator % right_denominator;
        match (left_remainder == 0, right_remainder == 0) {
            (true, true) => return Ordering::Equal,
            (true, false) => {
                return if reversed {
                    Ordering::Greater
                } else {
                    Ordering::Less
                }
            }
            (false, true) => {
                return if reversed {
                    Ordering::Less
                } else {
                    Ordering::Greater
                }
            }
            (false, false) => {
                left_numerator = left_denominator;
                left_denominator = left_remainder;
                right_numerator = right_denominator;
                right_denominator = right_remainder;
                reversed = !reversed;
            }
        }
    }
}

fn gcd(mut left: u128, mut right: u128) -> u128 {
    while right != 0 {
        (left, right) = (right, left % right);
    }
    left.max(1)
}

fn overflow_error() -> BeatGridError {
    BeatGridError("checked rational arithmetic overflowed i128".into())
}

impl fmt::Display for Rational {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.denominator == 1 {
            write!(f, "{}", self.numerator)
        } else {
            write!(f, "{}/{}", self.numerator, self.denominator)
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct BeatGridError(pub String);

impl fmt::Display for BeatGridError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for BeatGridError {}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct TempoPoint {
    pub time_ms: Rational,
    pub beat_length_ms: Rational,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct BeatJump {
    pub time_ms: Rational,
    pub skipped_beats: Rational,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
struct Segment {
    start_time_ms: Rational,
    start_beat: Rational,
    beat_length_ms: Rational,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
struct JumpGap {
    time_ms: Rational,
    before_beat: Rational,
    after_beat: Rational,
}

/// Piecewise-constant tempo map with right-continuous beat jumps and exact checked arithmetic.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct TimingMap {
    segments: Vec<Segment>,
    jumps: Vec<JumpGap>,
    tempo_boundaries: Vec<Rational>,
}

impl TimingMap {
    pub fn build(
        tempo_points: &[TempoPoint],
        beat_jumps: &[BeatJump],
        global_offset_ms: Rational,
    ) -> Result<Self, BeatGridError> {
        if tempo_points.is_empty() {
            return Err(BeatGridError("at least one tempo point is required".into()));
        }
        let mut tempos = tempo_points.to_vec();
        for point in &mut tempos {
            point.time_ms = point.time_ms.checked_add(global_offset_ms)?;
            if point.beat_length_ms <= Rational::ZERO {
                return Err(BeatGridError("beat lengths must be positive".into()));
            }
        }
        tempos.sort_by_key(|point| point.time_ms);
        if tempos
            .windows(2)
            .any(|pair| pair[0].time_ms == pair[1].time_ms)
        {
            return Err(BeatGridError(
                "tempo points cannot share a timestamp".into(),
            ));
        }
        let mut jumps = beat_jumps.to_vec();
        for jump in &mut jumps {
            jump.time_ms = jump.time_ms.checked_add(global_offset_ms)?;
            if jump.skipped_beats <= Rational::ZERO {
                return Err(BeatGridError(
                    "beat jumps must skip a positive duration".into(),
                ));
            }
        }
        jumps.sort_by_key(|jump| jump.time_ms);
        if jumps
            .windows(2)
            .any(|pair| pair[0].time_ms == pair[1].time_ms)
        {
            return Err(BeatGridError("beat jumps cannot share a timestamp".into()));
        }
        if jumps
            .first()
            .is_some_and(|jump| jump.time_ms < tempos[0].time_ms)
        {
            return Err(BeatGridError(
                "beat jumps must be at or after the initial tempo point".into(),
            ));
        }

        #[derive(Clone, Copy)]
        enum Event {
            Tempo(TempoPoint),
            Jump(BeatJump),
        }
        let mut events: Vec<(Rational, u8, Event)> = tempos
            .iter()
            .copied()
            .map(|point| (point.time_ms, 0, Event::Tempo(point)))
            .chain(
                jumps
                    .iter()
                    .copied()
                    .map(|jump| (jump.time_ms, 1, Event::Jump(jump))),
            )
            .collect();
        events.sort_by_key(|(time, order, _)| (*time, *order));
        let mut segments = Vec::with_capacity(events.len());
        let mut jump_gaps = Vec::with_capacity(jumps.len());
        let mut current_time = tempos[0].time_ms;
        let mut current_beat = Rational::ZERO;
        let mut beat_length = tempos[0].beat_length_ms;
        segments.push(Segment {
            start_time_ms: current_time,
            start_beat: current_beat,
            beat_length_ms: beat_length,
        });
        let mut initial_tempo_seen = false;
        for (time, _, event) in events {
            if let Event::Tempo(point) = event {
                if !initial_tempo_seen && point.time_ms == tempos[0].time_ms {
                    initial_tempo_seen = true;
                    continue;
                }
            }
            let elapsed = time.checked_sub(current_time)?;
            if elapsed < Rational::ZERO {
                return Err(BeatGridError("timing events are out of order".into()));
            }
            current_beat = current_beat.checked_add(elapsed.checked_div(beat_length)?)?;
            current_time = time;
            match event {
                Event::Tempo(point) => {
                    beat_length = point.beat_length_ms;
                    segments.push(Segment {
                        start_time_ms: time,
                        start_beat: current_beat,
                        beat_length_ms: beat_length,
                    });
                }
                Event::Jump(jump) => {
                    let before_beat = current_beat;
                    current_beat = current_beat.checked_add(jump.skipped_beats)?;
                    jump_gaps.push(JumpGap {
                        time_ms: time,
                        before_beat,
                        after_beat: current_beat,
                    });
                    segments.push(Segment {
                        start_time_ms: time,
                        start_beat: current_beat,
                        beat_length_ms: beat_length,
                    });
                }
            }
        }
        Ok(Self {
            segments,
            jumps: jump_gaps,
            tempo_boundaries: tempos.iter().map(|point| point.time_ms).collect(),
        })
    }

    pub fn from_chart(
        chart: &Chart,
        beat_jumps: &[BeatJump],
        global_offset_ms: Rational,
    ) -> Result<Self, BeatGridError> {
        let tempo_points = chart
            .timing_points
            .iter()
            .filter(|point| point.uninherited)
            .map(|point| {
                if point.beat_length <= 0.0 {
                    return Err(BeatGridError(
                        "chart tempo points must have positive beat lengths".into(),
                    ));
                }
                Ok(TempoPoint {
                    time_ms: Rational::from_f64(point.time)?,
                    beat_length_ms: Rational::from_f64(point.beat_length)?,
                })
            })
            .collect::<Result<Vec<_>, BeatGridError>>()?;
        Self::build(&tempo_points, beat_jumps, global_offset_ms)
    }

    pub fn time_to_beat(&self, time_ms: Rational) -> Result<Rational, BeatGridError> {
        let index = self
            .segments
            .partition_point(|segment| segment.start_time_ms <= time_ms)
            .saturating_sub(1);
        let segment = self
            .segments
            .get(index)
            .ok_or_else(|| BeatGridError("timing map has no segments".into()))?;
        segment.start_beat.checked_add(
            time_ms
                .checked_sub(segment.start_time_ms)?
                .checked_div(segment.beat_length_ms)?,
        )
    }

    pub fn beat_to_time(&self, beat: Rational) -> Result<Rational, BeatGridError> {
        if self
            .jumps
            .iter()
            .any(|jump| beat > jump.before_beat && beat < jump.after_beat)
        {
            return Err(BeatGridError(format!(
                "beat {beat} lies inside a skipped beat interval"
            )));
        }
        let index = self
            .segments
            .partition_point(|segment| segment.start_beat <= beat)
            .saturating_sub(1);
        let segment = self
            .segments
            .get(index)
            .ok_or_else(|| BeatGridError("timing map has no segments".into()))?;
        segment.start_time_ms.checked_add(
            beat.checked_sub(segment.start_beat)?
                .checked_mul(segment.beat_length_ms)?,
        )
    }

    pub fn tempo_boundaries(&self) -> Vec<Rational> {
        self.tempo_boundaries.clone()
    }

    pub fn discontinuity_times(&self) -> Vec<Rational> {
        self.jumps.iter().map(|jump| jump.time_ms).collect()
    }

    fn is_tempo_boundary(&self, time: Rational) -> bool {
        self.tempo_boundaries.binary_search(&time).is_ok()
    }

    fn is_discontinuity(&self, time: Rational) -> bool {
        self.jumps
            .binary_search_by_key(&time, |jump| jump.time_ms)
            .is_ok()
    }

    fn crosses_discontinuity(&self, start: Rational, end: Rational) -> bool {
        let index = self.jumps.partition_point(|jump| jump.time_ms < start);
        self.jumps
            .get(index)
            .is_some_and(|jump| jump.time_ms <= end)
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct PlanConfig {
    pub subdivisions_per_beat: Vec<u16>,
    pub max_displacement_ms: u32,
    pub max_hold_duration_change_ms: u32,
    pub displacement_weight: u32,
    pub subdivision_weight: u32,
    pub hold_duration_weight: u32,
    pub global_offset_ms: i64,
    pub max_candidates_per_chord: usize,
}

impl Default for PlanConfig {
    fn default() -> Self {
        Self {
            subdivisions_per_beat: vec![1, 2, 3, 4, 6, 8],
            max_displacement_ms: 80,
            max_hold_duration_change_ms: 20,
            displacement_weight: 1,
            subdivision_weight: 4,
            hold_duration_weight: 8,
            global_offset_ms: 0,
            max_candidates_per_chord: 64,
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UncertaintyFlag {
    BinaryFloatTiming,
    TimestampRoundedToMilliseconds,
    HoldEndRoundedToMilliseconds,
    TempoBoundary,
    TimingDiscontinuity,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct RepairItem {
    pub object_index: usize,
    pub original_start_ms: i64,
    pub proposed_start_ms: i64,
    pub original_end_ms: i64,
    pub proposed_end_ms: i64,
    pub original_beat: Rational,
    pub proposed_grid_beat: Rational,
    pub subdivision_per_beat: u16,
    pub constraint_explanations: Vec<String>,
    pub uncertainty_flags: Vec<UncertaintyFlag>,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize, Default)]
pub struct RepairCost {
    pub displacement_ms: i128,
    pub subdivision_complexity: i128,
    pub chord_coherence_penalty: i128,
    pub hold_duration_change_ms: i128,
    pub total: i128,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct RepairPlan {
    pub schema_version: u32,
    pub objective: RepairCost,
    pub repairs: Vec<RepairItem>,
    pub constraint_explanations: Vec<String>,
    pub uncertainty_flags: Vec<UncertaintyFlag>,
}

#[derive(Clone, Debug)]
struct GroupCandidate {
    timestamp_ms: i64,
    grid_beat: Rational,
    subdivision: u16,
    cost: RepairCost,
    repairs: Vec<RepairItem>,
}

#[derive(Clone, Debug)]
struct ChordGroup {
    original_time_ms: i64,
    indices: Vec<usize>,
}

pub fn propose(
    chart: &Chart,
    beat_jumps: &[BeatJump],
    config: &PlanConfig,
) -> Result<RepairPlan, BeatGridError> {
    validate_config(config)?;
    let offset = Rational::from_i64(config.global_offset_ms);
    let timing_map = TimingMap::from_chart(chart, beat_jumps, offset)?;
    let groups = chord_groups(chart)?;
    let mut layers = Vec::with_capacity(groups.len());
    for group in &groups {
        let candidates = candidates_for_group(chart, group, &timing_map, config)?;
        if candidates.is_empty() {
            return Err(BeatGridError(format!(
                "no feasible grid candidate for chord at {} ms",
                group.original_time_ms
            )));
        }
        layers.push(candidates);
    }
    let chosen = solve_layers(&layers)?;
    let mut repairs = Vec::with_capacity(chart.hit_objects.len());
    let mut objective = RepairCost::default();
    for (layer, candidate_index) in layers.iter().zip(chosen) {
        let candidate = &layer[candidate_index];
        add_cost(&mut objective, &candidate.cost)?;
        repairs.extend(candidate.repairs.iter().cloned());
    }
    repairs.sort_by_key(|item| item.object_index);
    let mut uncertainty_flags = Vec::new();
    if chart.timing_points.iter().any(|point| point.uninherited) {
        uncertainty_flags.push(UncertaintyFlag::BinaryFloatTiming);
    }
    for flag in repairs
        .iter()
        .flat_map(|repair| repair.uncertainty_flags.iter())
    {
        if !uncertainty_flags.contains(flag) {
            uncertainty_flags.push(flag.clone());
        }
    }
    let mut explanations = vec![
        "chord members with one original timestamp share one proposed timestamp".into(),
        "distinct onset groups remain strictly ordered".into(),
        "long-note beat duration is retained subject to the configured millisecond bound".into(),
        "cost combines displacement, subdivision complexity, and hold-duration change while chord coherence and onset order remain hard constraints".into(),
    ];
    if !uncertainty_flags.is_empty() {
        explanations.push(
            "chart timing values came from binary floating-point parser fields converted to their exact binary rationals".into(),
        );
    }
    Ok(RepairPlan {
        schema_version: 1,
        objective,
        repairs,
        constraint_explanations: explanations,
        uncertainty_flags,
    })
}

fn validate_config(config: &PlanConfig) -> Result<(), BeatGridError> {
    if config.subdivisions_per_beat.is_empty()
        || config.subdivisions_per_beat.contains(&0)
        || config.subdivisions_per_beat.len() > 64
    {
        return Err(BeatGridError(
            "subdivisions_per_beat must contain 1 to 64 positive values".into(),
        ));
    }
    if config.max_candidates_per_chord == 0 || config.max_candidates_per_chord > 128 {
        return Err(BeatGridError(
            "max_candidates_per_chord must be between 1 and 128".into(),
        ));
    }
    Ok(())
}

fn chord_groups(chart: &Chart) -> Result<Vec<ChordGroup>, BeatGridError> {
    let mut by_time = BTreeMap::<i64, Vec<usize>>::new();
    for (index, object) in chart.hit_objects.iter().enumerate() {
        if object.is_hold && object.end_time <= object.time {
            return Err(BeatGridError(format!(
                "hold object {index} must end after it starts"
            )));
        }
        if !object.is_hold && object.end_time != object.time {
            return Err(BeatGridError(format!(
                "tap object {index} must have identical start and end timestamps"
            )));
        }
        by_time.entry(object.time).or_default().push(index);
    }
    Ok(by_time
        .into_iter()
        .map(|(original_time_ms, indices)| ChordGroup {
            original_time_ms,
            indices,
        })
        .collect())
}

fn candidates_for_group(
    chart: &Chart,
    group: &ChordGroup,
    timing_map: &TimingMap,
    config: &PlanConfig,
) -> Result<Vec<GroupCandidate>, BeatGridError> {
    let original_start = Rational::from_i64(group.original_time_ms);
    let original_beat = timing_map.time_to_beat(original_start)?;
    let max_displacement = i128::from(config.max_displacement_ms);
    let mut candidates = Vec::new();
    for &subdivision in &config.subdivisions_per_beat {
        let scaled_beat = original_beat.checked_mul(Rational::from_i64(i64::from(subdivision)))?;
        let floor_tick = scaled_beat.floor();
        let ceil_tick = if scaled_beat.is_integer() {
            floor_tick
        } else {
            floor_tick.checked_add(1).ok_or_else(overflow_error)?
        };
        for tick in [floor_tick, ceil_tick] {
            let grid_beat = Rational::new(tick, i128::from(subdivision))?;
            let exact_start = match timing_map.beat_to_time(grid_beat) {
                Ok(time) => time,
                Err(_) => continue,
            };
            let proposed_start = exact_start.round_to_i64()?;
            let displacement =
                (i128::from(proposed_start) - i128::from(group.original_time_ms)).abs();
            if displacement > max_displacement {
                continue;
            }
            let actual_start_beat = timing_map.time_to_beat(Rational::from_i64(proposed_start))?;
            let mut repairs = Vec::with_capacity(group.indices.len());
            let mut cost = RepairCost {
                displacement_ms: displacement
                    .checked_mul(group.indices.len() as i128)
                    .ok_or_else(overflow_error)?,
                subdivision_complexity: i128::from(subdivision),
                ..RepairCost::default()
            };
            for &object_index in &group.indices {
                let object = &chart.hit_objects[object_index];
                let original_end = Rational::from_i64(object.end_time);
                let mut proposed_end = proposed_start;
                let mut duration_change = 0_i128;
                let mut uncertainty_flags = Vec::new();
                if exact_start != Rational::from_i64(proposed_start) {
                    uncertainty_flags.push(UncertaintyFlag::TimestampRoundedToMilliseconds);
                }
                if timing_map.is_tempo_boundary(exact_start) {
                    uncertainty_flags.push(UncertaintyFlag::TempoBoundary);
                }
                if timing_map.crosses_discontinuity(original_start, original_end)
                    || timing_map.is_discontinuity(exact_start)
                {
                    uncertainty_flags.push(UncertaintyFlag::TimingDiscontinuity);
                }
                if object.is_hold {
                    let original_end_beat = timing_map.time_to_beat(original_end)?;
                    let original_duration_beats = original_end_beat.checked_sub(original_beat)?;
                    let proposed_end_beat =
                        actual_start_beat.checked_add(original_duration_beats)?;
                    let exact_end = match timing_map.beat_to_time(proposed_end_beat) {
                        Ok(time) => time,
                        Err(_) => {
                            repairs.clear();
                            break;
                        }
                    };
                    proposed_end = exact_end.round_to_i64()?;
                    if exact_end != Rational::from_i64(proposed_end) {
                        uncertainty_flags.push(UncertaintyFlag::HoldEndRoundedToMilliseconds);
                    }
                    if timing_map.is_tempo_boundary(exact_end) {
                        uncertainty_flags.push(UncertaintyFlag::TempoBoundary);
                    }
                    if timing_map.is_discontinuity(exact_end)
                        || timing_map
                            .crosses_discontinuity(Rational::from_i64(proposed_start), exact_end)
                    {
                        uncertainty_flags.push(UncertaintyFlag::TimingDiscontinuity);
                    }
                    if proposed_end <= proposed_start {
                        repairs.clear();
                        break;
                    }
                    duration_change = (i128::from(proposed_end)
                        - i128::from(proposed_start)
                        - (i128::from(object.end_time) - i128::from(object.time)))
                    .abs();
                    if duration_change > i128::from(config.max_hold_duration_change_ms) {
                        repairs.clear();
                        break;
                    }
                    cost.hold_duration_change_ms = cost
                        .hold_duration_change_ms
                        .checked_add(duration_change)
                        .ok_or_else(overflow_error)?;
                }
                cost.displacement_ms = cost
                    .displacement_ms
                    .checked_add(if object.is_hold {
                        (i128::from(proposed_end) - i128::from(object.end_time)).abs()
                    } else {
                        0
                    })
                    .ok_or_else(overflow_error)?;
                let mut explanations = vec![format!(
                    "start displacement is {displacement} ms within the {} ms bound",
                    config.max_displacement_ms
                )];
                if group.indices.len() > 1 {
                    explanations.push(format!(
                        "{} notes at {} ms retain chord coherence",
                        group.indices.len(),
                        group.original_time_ms
                    ));
                }
                if object.is_hold {
                    explanations.push(format!(
                        "hold duration changes by {duration_change} ms within the configured bound"
                    ));
                }
                repairs.push(RepairItem {
                    object_index,
                    original_start_ms: object.time,
                    proposed_start_ms: proposed_start,
                    original_end_ms: object.end_time,
                    proposed_end_ms: proposed_end,
                    original_beat,
                    proposed_grid_beat: grid_beat,
                    subdivision_per_beat: subdivision,
                    constraint_explanations: explanations,
                    uncertainty_flags,
                });
            }
            if repairs.len() != group.indices.len() {
                continue;
            }
            cost.total = weighted_total(&cost, config)?;
            candidates.push(GroupCandidate {
                timestamp_ms: proposed_start,
                grid_beat,
                subdivision,
                cost,
                repairs,
            });
        }
    }
    candidates.sort_by_key(|candidate| {
        (
            candidate.timestamp_ms,
            candidate.subdivision,
            candidate.grid_beat,
        )
    });
    candidates.dedup_by(|left, right| left.timestamp_ms == right.timestamp_ms);
    if candidates.len() > config.max_candidates_per_chord {
        candidates.truncate(config.max_candidates_per_chord);
    }
    Ok(candidates)
}

fn weighted_total(cost: &RepairCost, config: &PlanConfig) -> Result<i128, BeatGridError> {
    let displacement = cost
        .displacement_ms
        .checked_mul(i128::from(config.displacement_weight))
        .ok_or_else(overflow_error)?;
    let subdivision = cost
        .subdivision_complexity
        .checked_mul(i128::from(config.subdivision_weight))
        .ok_or_else(overflow_error)?;
    let hold = cost
        .hold_duration_change_ms
        .checked_mul(i128::from(config.hold_duration_weight))
        .ok_or_else(overflow_error)?;
    displacement
        .checked_add(subdivision)
        .and_then(|total| total.checked_add(hold))
        .ok_or_else(overflow_error)
}

fn add_cost(total: &mut RepairCost, addition: &RepairCost) -> Result<(), BeatGridError> {
    total.displacement_ms = total
        .displacement_ms
        .checked_add(addition.displacement_ms)
        .ok_or_else(overflow_error)?;
    total.subdivision_complexity = total
        .subdivision_complexity
        .checked_add(addition.subdivision_complexity)
        .ok_or_else(overflow_error)?;
    total.chord_coherence_penalty = total
        .chord_coherence_penalty
        .checked_add(addition.chord_coherence_penalty)
        .ok_or_else(overflow_error)?;
    total.hold_duration_change_ms = total
        .hold_duration_change_ms
        .checked_add(addition.hold_duration_change_ms)
        .ok_or_else(overflow_error)?;
    total.total = total
        .total
        .checked_add(addition.total)
        .ok_or_else(overflow_error)?;
    Ok(())
}

fn solve_layers(layers: &[Vec<GroupCandidate>]) -> Result<Vec<usize>, BeatGridError> {
    let costs: Vec<Vec<i128>> = layers
        .iter()
        .map(|layer| layer.iter().map(|candidate| candidate.cost.total).collect())
        .collect();
    let (_, path) = solve_with_compatibility(&costs, |layer, previous, current| {
        layers[layer - 1][previous].timestamp_ms < layers[layer][current].timestamp_ms
    })?
    .ok_or_else(|| BeatGridError("no ordered sequence of grid candidates exists".into()))?;
    Ok(path)
}

fn candidate_graph(layers: &[Vec<GroupCandidate>]) -> (Vec<Vec<i128>>, Vec<Vec<Vec<bool>>>) {
    let costs = layers
        .iter()
        .map(|layer| layer.iter().map(|candidate| candidate.cost.total).collect())
        .collect();
    let compatible = layers
        .windows(2)
        .map(|pair| {
            pair[0]
                .iter()
                .map(|previous| {
                    pair[1]
                        .iter()
                        .map(|current| previous.timestamp_ms < current.timestamp_ms)
                        .collect()
                })
                .collect()
        })
        .collect();
    (costs, compatible)
}

fn solve_graph(
    costs: &[Vec<i128>],
    compatible: &[Vec<Vec<bool>>],
) -> Result<Option<(i128, Vec<usize>)>, BeatGridError> {
    if compatible.len() != costs.len().saturating_sub(1) {
        return Err(BeatGridError("invalid dynamic-program graph shape".into()));
    }
    for (layer, transitions) in compatible.iter().enumerate() {
        if transitions.len() != costs[layer].len()
            || transitions
                .iter()
                .any(|row| row.len() != costs[layer + 1].len())
        {
            return Err(BeatGridError(
                "invalid dynamic-program transition shape".into(),
            ));
        }
    }
    solve_with_compatibility(costs, |layer, previous, current| {
        compatible[layer - 1][previous][current]
    })
}

fn solve_with_compatibility(
    costs: &[Vec<i128>],
    mut is_compatible: impl FnMut(usize, usize, usize) -> bool,
) -> Result<Option<(i128, Vec<usize>)>, BeatGridError> {
    if costs.is_empty() {
        return Ok(Some((0, Vec::new())));
    }
    if costs.iter().any(Vec::is_empty) {
        return Ok(None);
    }
    #[derive(Clone, Copy)]
    struct State {
        cost: i128,
        previous: Option<usize>,
        lexicographic_rank: usize,
    }

    let mut rows: Vec<Vec<Option<State>>> = Vec::with_capacity(costs.len());
    rows.push(
        costs[0]
            .iter()
            .enumerate()
            .map(|(index, cost)| {
                Some(State {
                    cost: *cost,
                    previous: None,
                    lexicographic_rank: index,
                })
            })
            .collect(),
    );
    for layer_index in 1..costs.len() {
        let previous_row = &rows[layer_index - 1];
        let mut row = vec![None; costs[layer_index].len()];
        for (current_index, current_cost) in costs[layer_index].iter().enumerate() {
            for (previous_index, previous_state) in previous_row.iter().enumerate() {
                let Some(previous_state) = previous_state else {
                    continue;
                };
                if !is_compatible(layer_index, previous_index, current_index) {
                    continue;
                }
                let score = previous_state
                    .cost
                    .checked_add(*current_cost)
                    .ok_or_else(overflow_error)?;
                let replace = row[current_index].as_ref().is_none_or(|best: &State| {
                    score < best.cost
                        || (score == best.cost
                            && previous_state.lexicographic_rank
                                < previous_row[best.previous.unwrap()]
                                    .unwrap()
                                    .lexicographic_rank)
                });
                if replace {
                    row[current_index] = Some(State {
                        cost: score,
                        previous: Some(previous_index),
                        lexicographic_rank: 0,
                    });
                }
            }
        }
        let mut rank_order: Vec<usize> = row
            .iter()
            .enumerate()
            .filter_map(|(index, state)| state.map(|_| index))
            .collect();
        rank_order.sort_by_key(|&current_index| {
            let state = row[current_index].unwrap();
            let previous_rank = previous_row[state.previous.unwrap()]
                .unwrap()
                .lexicographic_rank;
            (previous_rank, current_index)
        });
        for (rank, current_index) in rank_order.into_iter().enumerate() {
            row[current_index].as_mut().unwrap().lexicographic_rank = rank;
        }
        rows.push(row);
    }
    let Some((mut final_index, final_state)) = rows.last().and_then(|row| {
        row.iter()
            .enumerate()
            .filter_map(|(index, state)| state.map(|state| (index, state)))
            .min_by_key(|(_, state)| (state.cost, state.lexicographic_rank))
    }) else {
        return Ok(None);
    };
    let mut path = Vec::with_capacity(costs.len());
    path.push(final_index);
    for layer_index in (1..costs.len()).rev() {
        final_index = rows[layer_index][final_index].unwrap().previous.unwrap();
        path.push(final_index);
    }
    path.reverse();
    Ok(Some((final_state.cost, path)))
}

/// Compare the layered optimizer with exhaustive search on a chart of at most ten notes.
pub fn verify_small_optimizer(
    chart: &Chart,
    beat_jumps: &[BeatJump],
    config: &PlanConfig,
    max_assignments: usize,
) -> Result<bool, BeatGridError> {
    if chart.hit_objects.len() > oracle::MAX_ORACLE_NOTES {
        return Err(BeatGridError(format!(
            "exhaustive verification supports at most {} notes",
            oracle::MAX_ORACLE_NOTES
        )));
    }
    validate_config(config)?;
    let timing_map = TimingMap::from_chart(
        chart,
        beat_jumps,
        Rational::from_i64(config.global_offset_ms),
    )?;
    let groups = chord_groups(chart)?;
    let mut layers = Vec::with_capacity(groups.len());
    for group in &groups {
        layers.push(candidates_for_group(chart, group, &timing_map, config)?);
    }
    let (costs, compatible) = candidate_graph(&layers);
    let dynamic_result = solve_graph(&costs, &compatible)?;
    let exhaustive_result = oracle::solve(&costs, &compatible, max_assignments)
        .map_err(|error| BeatGridError(error.to_string()))?;
    Ok(dynamic_result == exhaustive_result)
}

/// Returns a cloned chart preview after checking every repair against its source object.
pub fn dry_run_apply(chart: &Chart, plan: &RepairPlan) -> Result<Chart, BeatGridError> {
    if plan.schema_version != 1 {
        return Err(BeatGridError(format!(
            "unsupported repair-plan schema version {}",
            plan.schema_version
        )));
    }
    if plan.repairs.len() != chart.hit_objects.len() {
        return Err(BeatGridError(
            "repair plan must contain exactly one entry per chart object".into(),
        ));
    }
    let mut preview = chart.clone();
    let mut seen = vec![false; preview.hit_objects.len()];
    for item in &plan.repairs {
        let Some(seen_entry) = seen.get_mut(item.object_index) else {
            return Err(BeatGridError(format!(
                "repair references missing object {}",
                item.object_index
            )));
        };
        if *seen_entry {
            return Err(BeatGridError(format!(
                "repair references object {} more than once",
                item.object_index
            )));
        }
        *seen_entry = true;
        let object = preview
            .hit_objects
            .get_mut(item.object_index)
            .ok_or_else(|| {
                BeatGridError(format!(
                    "repair references missing object {}",
                    item.object_index
                ))
            })?;
        if object.time != item.original_start_ms || object.end_time != item.original_end_ms {
            return Err(BeatGridError(format!(
                "object {} no longer matches the repair plan source timestamps",
                item.object_index
            )));
        }
        if (object.is_hold && item.proposed_end_ms <= item.proposed_start_ms)
            || (!object.is_hold && item.proposed_end_ms != item.proposed_start_ms)
        {
            return Err(BeatGridError(format!(
                "repair gives object {} an invalid duration",
                item.object_index
            )));
        }
        object.time = item.proposed_start_ms;
        object.end_time = item.proposed_end_ms;
    }
    if seen.iter().any(|present| !present) {
        return Err(BeatGridError("repair plan is missing chart objects".into()));
    }
    let mut order: Vec<usize> = (0..chart.hit_objects.len()).collect();
    order.sort_by_key(|&index| chart.hit_objects[index].time);
    let mut cursor = 0;
    while cursor < order.len() {
        let group_start = cursor;
        let original_time = chart.hit_objects[order[cursor]].time;
        let proposed_time = preview.hit_objects[order[cursor]].time;
        cursor += 1;
        while cursor < order.len() && chart.hit_objects[order[cursor]].time == original_time {
            if preview.hit_objects[order[cursor]].time != proposed_time {
                return Err(BeatGridError(format!(
                    "repair splits the chord at {original_time} ms"
                )));
            }
            cursor += 1;
        }
        if cursor < order.len() && preview.hit_objects[order[cursor]].time <= proposed_time {
            return Err(BeatGridError(format!(
                "repair changes onset order after object {}",
                order[group_start]
            )));
        }
    }
    Ok(preview)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tempo(time_ms: i64, beat_length_ms: i64) -> TempoPoint {
        TempoPoint {
            time_ms: Rational::from_i64(time_ms),
            beat_length_ms: Rational::from_i64(beat_length_ms),
        }
    }

    fn chart(objects: Vec<mania_parser::HitObject>) -> Chart {
        Chart {
            version: 1,
            keys: 4,
            timing_points: vec![mania_parser::TimingPoint {
                time: 0.0,
                beat_length: 500.0,
                uninherited: true,
            }],
            hit_objects: objects,
            ..Chart::default()
        }
    }

    #[test]
    fn rational_map_handles_negative_times_tempo_changes_and_beat_jumps() {
        let map = TimingMap::build(
            &[tempo(0, 500), tempo(1000, 250)],
            &[BeatJump {
                time_ms: Rational::from_i64(1500),
                skipped_beats: Rational::new(1, 2).unwrap(),
            }],
            Rational::from_i64(-100),
        )
        .unwrap();
        let negative = Rational::from_i64(-350);
        assert_eq!(
            map.time_to_beat(negative).unwrap(),
            Rational::new(-1, 2).unwrap()
        );
        assert_eq!(
            map.beat_to_time(Rational::new(7, 2).unwrap()).unwrap(),
            Rational::from_i64(1275)
        );
        assert!(map.beat_to_time(Rational::new(17, 4).unwrap()).is_err());
        assert_eq!(
            map.time_to_beat(Rational::from_i64(1400)).unwrap(),
            Rational::new(9, 2).unwrap()
        );
    }

    #[test]
    fn proposal_keeps_chords_and_hold_duration_with_a_read_only_preview() {
        let source = chart(vec![
            mania_parser::HitObject {
                time: 510,
                end_time: 510,
                column: 0,
                is_hold: false,
            },
            mania_parser::HitObject {
                time: 510,
                end_time: 510,
                column: 2,
                is_hold: false,
            },
            mania_parser::HitObject {
                time: 1010,
                end_time: 2010,
                column: 1,
                is_hold: true,
            },
        ]);
        let plan = propose(&source, &[], &PlanConfig::default()).unwrap();
        assert_eq!(
            plan.repairs[0].proposed_start_ms,
            plan.repairs[1].proposed_start_ms
        );
        assert_eq!(
            plan.repairs[2].proposed_end_ms - plan.repairs[2].proposed_start_ms,
            1000
        );
        let preview = dry_run_apply(&source, &plan).unwrap();
        assert_eq!(source.hit_objects[0].time, 510);
        assert_eq!(
            preview.hit_objects[0].time,
            plan.repairs[0].proposed_start_ms
        );
    }

    #[test]
    fn serialized_rationals_reject_invalid_denominators() {
        assert!(serde_json::from_str::<Rational>(r#"{"numerator":1,"denominator":0}"#).is_err());
        let value = Rational::new(6, -8).unwrap();
        assert_eq!(value, Rational::new(-3, 4).unwrap());
    }
}
