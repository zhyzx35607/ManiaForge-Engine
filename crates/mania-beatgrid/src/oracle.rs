//! Bounded exhaustive optimizer used to check small beat-grid instances.
use std::fmt;

/// Maximum chart size accepted by the small-instance oracle.
pub const MAX_ORACLE_NOTES: usize = 10;

/// Errors that prevent an exact exhaustive comparison.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum OracleError {
    TooManyNotes,
    AssignmentLimitExceeded { max_assignments: usize },
    InvalidShape(&'static str),
    CostOverflow,
}

impl fmt::Display for OracleError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::TooManyNotes => write!(
                f,
                "exhaustive oracle supports at most {MAX_ORACLE_NOTES} notes"
            ),
            Self::AssignmentLimitExceeded { max_assignments } => write!(
                f,
                "exhaustive search exceeds the limit of {max_assignments} assignments"
            ),
            Self::InvalidShape(reason) => write!(f, "invalid exhaustive-oracle input: {reason}"),
            Self::CostOverflow => write!(f, "exhaustive assignment cost exceeds i128"),
        }
    }
}

impl std::error::Error for OracleError {}

/// Find the minimum-cost compatible assignment by enumerating all bounded paths.
///
/// `compatible[layer][previous][current]` describes transitions between adjacent layers.
/// Equal-cost solutions use lexicographically smaller candidate indices as a stable tie-break.
pub fn solve(
    costs: &[Vec<i128>],
    compatible: &[Vec<Vec<bool>>],
    max_assignments: usize,
) -> Result<Option<(i128, Vec<usize>)>, OracleError> {
    if costs.len() > MAX_ORACLE_NOTES {
        return Err(OracleError::TooManyNotes);
    }
    if max_assignments == 0 {
        return Err(OracleError::AssignmentLimitExceeded { max_assignments });
    }
    if compatible.len() != costs.len().saturating_sub(1) {
        return Err(OracleError::InvalidShape(
            "there must be one transition matrix between each pair of layers",
        ));
    }
    for (layer, transitions) in compatible.iter().enumerate() {
        if transitions.len() != costs[layer].len()
            || transitions
                .iter()
                .any(|row| row.len() != costs[layer + 1].len())
        {
            return Err(OracleError::InvalidShape(
                "transition matrix dimensions must match adjacent candidate layers",
            ));
        }
    }

    let mut assignment_bound = 1usize;
    for layer in costs {
        if layer.is_empty() {
            return Ok(None);
        }
        assignment_bound = assignment_bound
            .checked_mul(layer.len())
            .filter(|&count| count <= max_assignments)
            .ok_or(OracleError::AssignmentLimitExceeded { max_assignments })?;
    }

    let mut choices = Vec::with_capacity(costs.len());
    let mut best = None;
    enumerate(0, 0, costs, compatible, &mut choices, &mut best)?;
    Ok(best)
}

fn enumerate(
    layer: usize,
    total: i128,
    costs: &[Vec<i128>],
    compatible: &[Vec<Vec<bool>>],
    choices: &mut Vec<usize>,
    best: &mut Option<(i128, Vec<usize>)>,
) -> Result<(), OracleError> {
    if layer == costs.len() {
        let is_better = match best.as_ref() {
            Some((best_cost, _)) => total < *best_cost,
            None => true,
        };
        if is_better {
            *best = Some((total, choices.clone()));
        }
        return Ok(());
    }

    for (candidate, &cost) in costs[layer].iter().enumerate() {
        if layer > 0 && !compatible[layer - 1][choices[layer - 1]][candidate] {
            continue;
        }
        let total = total.checked_add(cost).ok_or(OracleError::CostOverflow)?;
        choices.push(candidate);
        enumerate(layer + 1, total, costs, compatible, choices, best)?;
        choices.pop();
    }
    Ok(())
}
