//! Deterministic, locally calibratable Mania performance-point scoring.
//!
//! The model consumes chart attributes and judgment counts only. Accuracy curves,
//! skill weights, and rounding precision are explicit versioned profile inputs.

use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, fmt};

pub const PROFILE_VERSION: u32 = 3;
pub const ACCURACY_CURVE_VERSION: u32 = 1;
pub const REPORT_SCHEMA_VERSION: u32 = 1;
pub const ALGORITHM: &str = "maniaforge-performance-rating-v1";

const MAX_OBJECT_COUNT: u64 = 1_u64 << 53;
const MAX_ATTRIBUTE: f64 = 1_000_000.0;
const MAX_COMPONENTS: usize = 32;
const MAX_MODIFIERS: usize = 32;

/// A chart's difficulty inputs. The first three optional skills retain the
/// established density, chord, and jack attributes. Additional named skills
/// can be composed through matching `ScoreProfile::skill_weights` entries.
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct ChartDifficulty {
    pub object_count: u64,
    pub star_rating: f64,
    #[serde(default)]
    pub density: f64,
    #[serde(default)]
    pub chord: f64,
    #[serde(default)]
    pub jack: f64,
    #[serde(default)]
    pub skill_components: BTreeMap<String, f64>,
}

/// Alias emphasizing that chart attributes are the difficulty side of a score.
pub type DifficultyInput = ChartDifficulty;

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct ReplayJudgements {
    pub marvelous: u64,
    pub perfect: u64,
    pub great: u64,
    pub good: u64,
    pub ok: u64,
    pub miss: u64,
}

/// Judgment counts are the score input. The transparent representation keeps
/// fixture JSON concise while giving callers a named score type.
#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize)]
#[serde(transparent)]
pub struct Score(pub ReplayJudgements);

impl From<ReplayJudgements> for Score {
    fn from(judgements: ReplayJudgements) -> Self {
        Self(judgements)
    }
}

impl Score {
    pub fn judgements(self) -> ReplayJudgements {
        self.0
    }
}

/// A validated fraction in the inclusive range 0 through 1.
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
#[serde(transparent)]
pub struct Accuracy(f64);

impl Accuracy {
    pub fn new(fraction: f64) -> Result<Self, InputError> {
        if !fraction.is_finite() || !(0.0..=1.0).contains(&fraction) {
            return Err(InputError(vec![
                "invalid_accuracy: accuracy must be finite and between 0 and 1".into(),
            ]));
        }
        Ok(Self(canonical_zero(fraction)))
    }

    pub fn value(self) -> f64 {
        self.0
    }
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(tag = "type", content = "value", rename_all = "snake_case")]
pub enum Modifier {
    ScoreMultiplier(f64),
    DifficultyMultiplier(f64),
    AccuracyMultiplier(f64),
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(default, deny_unknown_fields)]
pub struct ScoreProfile {
    pub version: u32,
    pub name: String,
    /// Weights in judgment order, from marvelous through miss.
    pub judgment_weights: [f64; 6],
    pub difficulty_exponent: f64,
    pub object_scale: f64,
    pub density_weight: f64,
    pub chord_weight: f64,
    pub jack_weight: f64,
    pub skill_weights: BTreeMap<String, f64>,
    pub accuracy_curve: AccuracyCurve,
    /// Decimal places applied to every reported floating-point value.
    pub rounding_digits: u32,
}

impl Default for ScoreProfile {
    fn default() -> Self {
        Self {
            version: PROFILE_VERSION,
            name: "maniaforge-performance-v3".into(),
            judgment_weights: [1.0, 0.95, 0.8, 0.5, 0.2, 0.0],
            difficulty_exponent: 2.0,
            object_scale: 100.0,
            density_weight: 0.1,
            chord_weight: 0.1,
            jack_weight: 0.1,
            skill_weights: BTreeMap::new(),
            accuracy_curve: AccuracyCurve::default(),
            rounding_digits: 6,
        }
    }
}

/// Piecewise-linear mapping from normalized score accuracy to PP multiplier.
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(default, deny_unknown_fields)]
pub struct AccuracyCurve {
    pub version: u32,
    pub points: Vec<AccuracyPoint>,
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct AccuracyPoint {
    pub score: f64,
    pub multiplier: f64,
}

impl Default for AccuracyCurve {
    fn default() -> Self {
        Self {
            version: ACCURACY_CURVE_VERSION,
            points: vec![
                AccuracyPoint {
                    score: 0.0,
                    multiplier: 0.0,
                },
                AccuracyPoint {
                    score: 0.5,
                    multiplier: 0.0625,
                },
                AccuracyPoint {
                    score: 0.75,
                    multiplier: 0.31640625,
                },
                AccuracyPoint {
                    score: 0.9,
                    multiplier: 0.6561,
                },
                AccuracyPoint {
                    score: 1.0,
                    multiplier: 1.0,
                },
            ],
        }
    }
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct ScoreInput {
    pub schema_version: u32,
    pub chart: ChartDifficulty,
    pub replay: Score,
    #[serde(default)]
    pub profile: ScoreProfile,
    #[serde(default)]
    pub modifiers: Vec<Modifier>,
}

#[derive(Clone, Debug, Serialize)]
pub struct ScoreReport {
    pub schema_version: u32,
    pub algorithm: &'static str,
    pub profile_name: String,
    pub profile_version: u32,
    pub object_count: u64,
    pub score: Score,
    pub accuracy: AccuracyComponent,
    pub difficulty: DifficultyComponent,
    pub aggregation: Aggregation,
    pub rounding: Rounding,
}

#[derive(Clone, Debug, Serialize)]
pub struct AccuracyComponent {
    pub judgment_weights: [f64; 6],
    pub weighted_points: f64,
    pub maximum_points: f64,
    /// Fraction derived from the input judgment counts.
    pub judged_fraction: Accuracy,
    /// Fraction used for the curve, which may be supplied for score sweeps.
    pub fraction: Accuracy,
    pub curve_version: u32,
    pub curve_points: Vec<AccuracyPoint>,
    pub value: f64,
    pub score_override: bool,
}

#[derive(Clone, Debug, Serialize)]
pub struct DifficultyComponent {
    pub star_rating: f64,
    pub density: f64,
    pub chord: f64,
    pub jack: f64,
    pub skill_contributions: Vec<SkillContribution>,
    pub composite_rating: f64,
    pub exponent: f64,
    pub object_factor: f64,
    pub value: f64,
}

#[derive(Clone, Debug, Serialize)]
pub struct SkillContribution {
    pub name: String,
    pub rating: f64,
    pub weight: f64,
    pub weighted_rating: f64,
}

#[derive(Clone, Debug, Serialize)]
pub struct Aggregation {
    pub modifiers: Vec<ModifierContribution>,
    pub accuracy_modifier_product: f64,
    pub difficulty_modifier_product: f64,
    pub score_modifier_product: f64,
    pub modifier_product: f64,
    pub formula: &'static str,
    pub total: f64,
}

#[derive(Clone, Debug, Serialize)]
pub struct ModifierContribution {
    pub kind: &'static str,
    pub factor: f64,
}

#[derive(Clone, Debug, Serialize)]
pub struct Rounding {
    pub decimal_places: u32,
    pub mode: &'static str,
    pub scope: &'static str,
}

impl ScoreInput {
    /// Calculate using the accuracy derived from the judgment counts.
    pub fn calculate(&self) -> Result<ScoreReport, InputError> {
        self.calculate_inner(None)
    }

    /// Calculate at a validated score fraction. This is useful for synthetic
    /// calibration sweeps while retaining the source judgment counts in the
    /// report for comparison.
    pub fn calculate_for_accuracy(&self, accuracy: Accuracy) -> Result<ScoreReport, InputError> {
        self.calculate_inner(Some(accuracy))
    }

    fn calculate_inner(&self, score_override: Option<Accuracy>) -> Result<ScoreReport, InputError> {
        let errors = validate_input(self);
        if !errors.is_empty() {
            return Err(InputError(errors));
        }

        let chart = &self.chart;
        let profile = &self.profile;
        let counts = self.replay.0;
        let judgment_counts = [
            counts.marvelous,
            counts.perfect,
            counts.great,
            counts.good,
            counts.ok,
            counts.miss,
        ];
        let weighted_points = stable_sum(
            judgment_counts
                .iter()
                .zip(profile.judgment_weights)
                .map(|(count, weight)| *count as f64 * weight),
        );
        let maximum_points = chart.object_count as f64;
        let judged_fraction = Accuracy::new(weighted_points / maximum_points)?;
        let score_fraction = score_override.unwrap_or(judged_fraction);
        let curve_multiplier = evaluate_curve(&profile.accuracy_curve, score_fraction.value());

        let mut skill_contributions = Vec::with_capacity(3 + profile.skill_weights.len());
        add_skill_contribution(
            &mut skill_contributions,
            "density",
            chart.density,
            profile.density_weight,
        );
        add_skill_contribution(
            &mut skill_contributions,
            "chord",
            chart.chord,
            profile.chord_weight,
        );
        add_skill_contribution(
            &mut skill_contributions,
            "jack",
            chart.jack,
            profile.jack_weight,
        );
        for (name, weight) in &profile.skill_weights {
            let rating = chart.skill_components.get(name).copied().unwrap_or(0.0);
            add_skill_contribution(&mut skill_contributions, name, rating, *weight);
        }
        let composite_rating = stable_sum(
            std::iter::once(chart.star_rating).chain(
                skill_contributions
                    .iter()
                    .map(|contribution| contribution.weighted_rating),
            ),
        );
        let object_factor = (1.0 + chart.object_count as f64 / profile.object_scale).ln();
        let difficulty_value = composite_rating.powf(profile.difficulty_exponent) * object_factor;

        let mut modifier_product = 1.0;
        let mut accuracy_modifier_product = 1.0;
        let mut difficulty_modifier_product = 1.0;
        let mut score_modifier_product = 1.0;
        let mut modifiers = Vec::with_capacity(self.modifiers.len());
        for modifier in &self.modifiers {
            let factor = modifier_factor(modifier);
            modifier_product *= factor;
            match modifier {
                Modifier::AccuracyMultiplier(_) => accuracy_modifier_product *= factor,
                Modifier::DifficultyMultiplier(_) => difficulty_modifier_product *= factor,
                Modifier::ScoreMultiplier(_) => score_modifier_product *= factor,
            }
            modifiers.push(ModifierContribution {
                kind: modifier_kind(modifier),
                factor,
            });
        }
        let total = curve_multiplier
            * difficulty_value
            * accuracy_modifier_product
            * difficulty_modifier_product
            * score_modifier_product;
        let raw_values = [
            weighted_points,
            maximum_points,
            judged_fraction.value(),
            score_fraction.value(),
            curve_multiplier,
            composite_rating,
            object_factor,
            difficulty_value,
            modifier_product,
            accuracy_modifier_product,
            difficulty_modifier_product,
            score_modifier_product,
            total,
        ];
        if !raw_values.iter().all(|value| value.is_finite())
            || skill_contributions
                .iter()
                .any(|contribution| !contribution.weighted_rating.is_finite())
        {
            return Err(InputError(vec![
                "numeric_overflow: score calculation exceeded supported numeric range".into(),
            ]));
        }

        let digits = profile.rounding_digits;
        let round = |value| round_decimal(value, digits);
        let accuracy = AccuracyComponent {
            judgment_weights: profile.judgment_weights.map(canonical_zero),
            weighted_points: round(weighted_points),
            maximum_points: round(maximum_points),
            judged_fraction: Accuracy(round(judged_fraction.value())),
            fraction: Accuracy(round(score_fraction.value())),
            curve_version: profile.accuracy_curve.version,
            curve_points: profile
                .accuracy_curve
                .points
                .iter()
                .map(|point| AccuracyPoint {
                    score: canonical_zero(point.score),
                    multiplier: canonical_zero(point.multiplier),
                })
                .collect(),
            value: round(curve_multiplier),
            score_override: score_override.is_some(),
        };
        let difficulty = DifficultyComponent {
            star_rating: canonical_zero(chart.star_rating),
            density: canonical_zero(chart.density),
            chord: canonical_zero(chart.chord),
            jack: canonical_zero(chart.jack),
            skill_contributions: skill_contributions
                .into_iter()
                .map(|contribution| SkillContribution {
                    name: contribution.name,
                    rating: canonical_zero(contribution.rating),
                    weight: canonical_zero(contribution.weight),
                    weighted_rating: round(contribution.weighted_rating),
                })
                .collect(),
            composite_rating: round(composite_rating),
            exponent: canonical_zero(profile.difficulty_exponent),
            object_factor: round(object_factor),
            value: round(difficulty_value),
        };
        Ok(ScoreReport {
            schema_version: REPORT_SCHEMA_VERSION,
            algorithm: ALGORITHM,
            profile_name: profile.name.clone(),
            profile_version: profile.version,
            object_count: chart.object_count,
            score: self.replay,
            accuracy,
            difficulty,
            aggregation: Aggregation {
                modifiers,
                accuracy_modifier_product: round(accuracy_modifier_product),
                difficulty_modifier_product: round(difficulty_modifier_product),
                score_modifier_product: round(score_modifier_product),
                modifier_product: round(modifier_product),
                formula: "accuracy.value * difficulty.value * accuracy_modifier_product * difficulty_modifier_product * score_modifier_product",
                total: round(total),
            },
            rounding: Rounding {
                decimal_places: digits,
                mode: "nearest_ties_away_from_zero",
                scope: "derived_values",
            },
        })
    }
}

#[derive(Debug)]
pub struct InputError(pub Vec<String>);

impl fmt::Display for InputError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{}", self.0.join("; "))
    }
}

impl std::error::Error for InputError {}

struct SkillContributionValue {
    name: String,
    rating: f64,
    weight: f64,
    weighted_rating: f64,
}

fn add_skill_contribution(
    contributions: &mut Vec<SkillContributionValue>,
    name: &str,
    rating: f64,
    weight: f64,
) {
    if weight != 0.0 || rating != 0.0 {
        contributions.push(SkillContributionValue {
            name: name.to_owned(),
            rating,
            weight,
            weighted_rating: rating * weight,
        });
    }
}

fn modifier_factor(modifier: &Modifier) -> f64 {
    canonical_zero(match modifier {
        Modifier::ScoreMultiplier(factor)
        | Modifier::DifficultyMultiplier(factor)
        | Modifier::AccuracyMultiplier(factor) => *factor,
    })
}

fn modifier_kind(modifier: &Modifier) -> &'static str {
    match modifier {
        Modifier::ScoreMultiplier(_) => "score",
        Modifier::DifficultyMultiplier(_) => "difficulty",
        Modifier::AccuracyMultiplier(_) => "accuracy",
    }
}

fn evaluate_curve(curve: &AccuracyCurve, score: f64) -> f64 {
    for pair in curve.points.windows(2) {
        let left = pair[0];
        let right = pair[1];
        if score <= right.score {
            let fraction = (score - left.score) / (right.score - left.score);
            return left.multiplier + fraction * (right.multiplier - left.multiplier);
        }
    }
    1.0
}

fn validate_input(input: &ScoreInput) -> Vec<String> {
    let mut errors = Vec::new();
    if input.schema_version != 1 {
        errors.push("unsupported_schema: schema_version must be 1".into());
    }
    validate_chart(&input.chart, &mut errors);
    validate_profile(&input.profile, &mut errors);
    if input
        .chart
        .skill_components
        .keys()
        .any(|name| !input.profile.skill_weights.contains_key(name))
    {
        errors
            .push("unconfigured_skill: every named chart skill must have a profile weight".into());
    }
    validate_score(input.replay.0, input.chart.object_count, &mut errors);
    validate_modifiers(&input.modifiers, &mut errors);
    errors
}

fn validate_chart(chart: &ChartDifficulty, errors: &mut Vec<String>) {
    let attributes = [chart.star_rating, chart.density, chart.chord, chart.jack];
    if chart.object_count == 0 || chart.object_count > MAX_OBJECT_COUNT {
        errors.push(format!(
            "invalid_chart: object_count must be between 1 and {MAX_OBJECT_COUNT}"
        ));
    }
    if attributes
        .iter()
        .any(|value| !value.is_finite() || !(0.0..=MAX_ATTRIBUTE).contains(value))
        || chart.skill_components.len() > MAX_COMPONENTS
        || chart.skill_components.iter().any(|(name, value)| {
            name.trim().is_empty()
                || name.trim() != name
                || name.len() > 64
                || is_reserved_skill(name)
                || !value.is_finite()
                || !(0.0..=MAX_ATTRIBUTE).contains(value)
        })
    {
        errors.push(
            "invalid_chart: difficulty attributes must be finite, nonnegative, and within supported limits".into(),
        );
    }
}

fn validate_profile(profile: &ScoreProfile, errors: &mut Vec<String>) {
    let weights_are_ordered = profile
        .judgment_weights
        .windows(2)
        .all(|pair| pair[0] >= pair[1]);
    let skill_weights_valid = profile.skill_weights.len() <= MAX_COMPONENTS
        && profile.skill_weights.iter().all(|(name, weight)| {
            !name.trim().is_empty()
                && name.trim() == name
                && name.len() <= 64
                && !is_reserved_skill(name)
                && weight.is_finite()
                && (0.0..=10.0).contains(weight)
        });
    let curve_valid = validate_curve(&profile.accuracy_curve);
    if profile.version != PROFILE_VERSION
        || profile.name.trim().is_empty()
        || profile.name.len() > 96
        || profile.judgment_weights[0] != 1.0
        || profile
            .judgment_weights
            .iter()
            .any(|weight| !weight.is_finite() || !(0.0..=1.0).contains(weight))
        || !weights_are_ordered
        || !profile.difficulty_exponent.is_finite()
        || !(0.0..=8.0).contains(&profile.difficulty_exponent)
        || profile.difficulty_exponent == 0.0
        || !profile.object_scale.is_finite()
        || !(1.0e-6..=1.0e12).contains(&profile.object_scale)
        || [
            profile.density_weight,
            profile.chord_weight,
            profile.jack_weight,
        ]
        .iter()
        .any(|weight| !weight.is_finite() || !(0.0..=10.0).contains(weight))
        || !skill_weights_valid
        || !curve_valid
        || profile.rounding_digits > 12
    {
        errors.push(
            "invalid_profile: unsupported version or profile values outside supported ranges"
                .into(),
        );
    }
}

fn validate_curve(curve: &AccuracyCurve) -> bool {
    if curve.version != ACCURACY_CURVE_VERSION || curve.points.len() < 2 {
        return false;
    }
    if curve.points.iter().any(|point| {
        !point.score.is_finite()
            || !point.multiplier.is_finite()
            || !(0.0..=1.0).contains(&point.score)
            || !(0.0..=1.0).contains(&point.multiplier)
    }) {
        return false;
    }
    if curve.points[0].score != 0.0
        || curve.points[0].multiplier != 0.0
        || curve
            .points
            .last()
            .map(|point| (point.score, point.multiplier))
            != Some((1.0, 1.0))
    {
        return false;
    }
    curve
        .points
        .windows(2)
        .all(|pair| pair[0].score < pair[1].score && pair[0].multiplier <= pair[1].multiplier)
}

fn validate_score(score: ReplayJudgements, object_count: u64, errors: &mut Vec<String>) {
    let counts = [
        score.marvelous,
        score.perfect,
        score.great,
        score.good,
        score.ok,
        score.miss,
    ];
    let judged = counts
        .iter()
        .try_fold(0_u64, |sum, count| sum.checked_add(*count));
    if judged != Some(object_count) {
        errors.push(
            "judgment_count_mismatch: replay judgments must account for every chart object exactly once".into(),
        );
    }
}

fn validate_modifiers(modifiers: &[Modifier], errors: &mut Vec<String>) {
    if modifiers.len() > MAX_MODIFIERS {
        errors.push("invalid_modifier: at most 32 modifiers are supported".into());
    }
    let mut product = 1.0;
    for modifier in modifiers {
        let factor = modifier_factor(modifier);
        if !factor.is_finite() || !(0.0..=10.0).contains(&factor) {
            errors.push(
                "invalid_modifier: modifier factors must be finite values from 0 to 10".into(),
            );
            continue;
        }
        product *= factor;
    }
    if !product.is_finite() {
        errors.push("invalid_modifier: combined modifier product exceeds numeric range".into());
    }
}

fn is_reserved_skill(name: &str) -> bool {
    matches!(name, "density" | "chord" | "jack")
}

fn stable_sum(values: impl IntoIterator<Item = f64>) -> f64 {
    let mut sum = 0.0;
    let mut compensation = 0.0;
    for value in values {
        let adjusted = value - compensation;
        let next = sum + adjusted;
        compensation = (next - sum) - adjusted;
        sum = next;
    }
    sum
}

fn round_decimal(value: f64, digits: u32) -> f64 {
    let unit = 10_f64.powi(digits as i32);
    canonical_zero((value * unit).round() / unit)
}

fn canonical_zero(value: f64) -> f64 {
    if value == 0.0 {
        0.0
    } else {
        value
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> ScoreInput {
        ScoreInput {
            schema_version: 1,
            chart: ChartDifficulty {
                object_count: 4,
                star_rating: 2.0,
                density: 1.0,
                chord: 0.5,
                jack: 0.25,
                skill_components: BTreeMap::new(),
            },
            replay: ReplayJudgements {
                marvelous: 2,
                perfect: 1,
                great: 1,
                ..Default::default()
            }
            .into(),
            profile: ScoreProfile::default(),
            modifiers: vec![],
        }
    }

    #[test]
    fn reports_composed_skills_and_applies_typed_modifiers() {
        let mut input = sample();
        input.chart.skill_components.insert("stream".into(), 2.0);
        input.profile.skill_weights.insert("stream".into(), 0.5);
        let base = input.calculate().unwrap();
        assert_eq!(base.accuracy.fraction.value(), 0.9375);
        assert_eq!(base.difficulty.skill_contributions.len(), 4);
        assert_eq!(base.difficulty.composite_rating, 3.175);
        assert_eq!(base.rounding.mode, "nearest_ties_away_from_zero");

        input.modifiers = vec![
            Modifier::AccuracyMultiplier(0.5),
            Modifier::DifficultyMultiplier(2.0),
            Modifier::ScoreMultiplier(0.25),
        ];
        let modified = input.calculate().unwrap();
        assert_eq!(modified.aggregation.modifier_product, 0.25);
        assert_eq!(modified.aggregation.accuracy_modifier_product, 0.5);
        assert_eq!(modified.aggregation.difficulty_modifier_product, 2.0);
        assert!((modified.aggregation.total * 4.0 - base.aggregation.total).abs() < 5e-6);
    }

    #[test]
    fn curve_is_score_dependent_and_accuracy_override_is_reported() {
        let input = sample();
        let judged = input.calculate().unwrap();
        let lower = input
            .calculate_for_accuracy(Accuracy::new(0.5).unwrap())
            .unwrap();
        assert!(lower.aggregation.total < judged.aggregation.total);
        assert_eq!(lower.accuracy.judged_fraction.value(), 0.9375);
        assert_eq!(lower.accuracy.fraction.value(), 0.5);
        assert!(lower.accuracy.score_override);
        assert!(!judged.accuracy.score_override);
    }

    #[test]
    fn rejects_boundary_and_impossible_values() {
        let mut input = sample();
        input.chart.object_count = 0;
        assert!(input
            .calculate()
            .unwrap_err()
            .to_string()
            .contains("invalid_chart"));

        let mut input = sample();
        input.replay.0.miss = 1;
        assert!(input
            .calculate()
            .unwrap_err()
            .to_string()
            .contains("judgment_count_mismatch"));

        let mut input = sample();
        input.profile.accuracy_curve.points[2].multiplier = 0.01;
        assert!(input
            .calculate()
            .unwrap_err()
            .to_string()
            .contains("invalid_profile"));

        assert!(Accuracy::new(f64::NAN).is_err());
        assert!(Accuracy::new(1.000_001).is_err());
        assert!(!Accuracy::new(-0.0).unwrap().value().is_sign_negative());
    }

    #[test]
    fn boundary_accuracy_and_repeatable_json_are_stable() {
        let input = sample();
        for fraction in [0.0, 1.0] {
            let report = input
                .calculate_for_accuracy(Accuracy::new(fraction).unwrap())
                .unwrap();
            assert!(report.aggregation.total.is_finite());
        }
        let report = input.calculate().unwrap();
        let first = serde_json::to_vec(&report).unwrap();
        let second = serde_json::to_vec(&input.calculate().unwrap()).unwrap();
        assert_eq!(first, second);
    }
}
