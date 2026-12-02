use mania_parser::{Chart, HitObject};
use serde::{Deserialize, Serialize};
use std::fmt;

pub const FORMAT_VERSION: u8 = 1;
pub const MAX_JSON_BYTES: usize = 16 * 1024 * 1024;

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct DiffConfig {
    pub timing_tolerance_ms: u64,
}
impl Default for DiffConfig {
    fn default() -> Self {
        Self {
            timing_tolerance_ms: 8,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Change {
    Inserted {
        target_event: usize,
        note: HitNote,
    },
    Removed {
        source_event: usize,
        note: HitNote,
    },
    Moved {
        source_event: usize,
        target_event: usize,
        from: HitNote,
        to: HitNote,
    },
    Transformed {
        source_event: usize,
        target_event: usize,
        from: HitNote,
        to: HitNote,
    },
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct HitNote {
    pub time: i64,
    pub end_time: i64,
    pub lane: u8,
    pub hold: bool,
}
impl From<&HitObject> for HitNote {
    fn from(o: &HitObject) -> Self {
        Self {
            time: o.time,
            end_time: o.end_time,
            lane: o.column,
            hold: o.is_hold,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct ChartDiff {
    pub format: String,
    pub version: u8,
    pub source_fingerprint: String,
    pub target_fingerprint: String,
    pub changes: Vec<Change>,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct ChartPatch {
    pub format: String,
    pub version: u8,
    pub source_fingerprint: String,
    pub target_fingerprint: String,
    pub changes: Vec<Change>,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Conflict {
    pub message: String,
}
impl fmt::Display for Conflict {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}
impl std::error::Error for Conflict {}

pub fn diff(source: &Chart, target: &Chart, config: DiffConfig) -> ChartDiff {
    let a = &source.hit_objects;
    let b = &target.hit_objects;
    let mut paired = Vec::new();
    // Match same-lane events globally by nearest timing, with stable index tie breaks.
    let mut candidates = Vec::new();
    for (i, x) in a.iter().enumerate() {
        for (j, y) in b.iter().enumerate() {
            let delta = x.time.abs_diff(y.time);
            if x.column == y.column && delta <= config.timing_tolerance_ms {
                candidates.push((delta, i, j));
            }
        }
    }
    candidates.sort_unstable();
    let mut used_a = vec![false; a.len()];
    let mut used_b = vec![false; b.len()];
    for (_, i, j) in candidates {
        if !used_a[i] && !used_b[j] {
            used_a[i] = true;
            used_b[j] = true;
            paired.push((i, j));
        }
    }
    // Remaining events can represent lane moves when close in time; select one-to-one nearest matches.
    let mut moves = Vec::new();
    for (i, x) in a.iter().enumerate() {
        if used_a[i] {
            continue;
        }
        for (j, y) in b.iter().enumerate() {
            if !used_b[j] {
                moves.push((x.time.abs_diff(y.time), i, j));
            }
        }
    }
    moves.sort_unstable();
    for (delta, i, j) in moves {
        if delta <= config.timing_tolerance_ms && !used_a[i] && !used_b[j] {
            used_a[i] = true;
            used_b[j] = true;
            paired.push((i, j));
        }
    }
    paired.sort_unstable();
    let mut changes = Vec::new();
    for (i, j) in paired {
        let from = HitNote::from(&a[i]);
        let to = HitNote::from(&b[j]);
        if from == to {
            continue;
        }
        let moved = from.time != to.time || from.lane != to.lane;
        let transformed = from.end_time != to.end_time || from.hold != to.hold;
        if moved {
            changes.push(Change::Moved {
                source_event: i,
                target_event: j,
                from,
                to,
            });
        } else if transformed {
            changes.push(Change::Transformed {
                source_event: i,
                target_event: j,
                from,
                to,
            });
        }
    }
    for (i, o) in a.iter().enumerate() {
        if !used_a[i] {
            changes.push(Change::Removed {
                source_event: i,
                note: HitNote::from(o),
            });
        }
    }
    for (j, o) in b.iter().enumerate() {
        if !used_b[j] {
            changes.push(Change::Inserted {
                target_event: j,
                note: HitNote::from(o),
            });
        }
    }
    changes.sort_by_key(|c| match c {
        Change::Inserted { target_event, .. } => (*target_event, 3),
        Change::Removed { source_event, .. } => (*source_event, 0),
        Change::Moved { source_event, .. } => (*source_event, 1),
        Change::Transformed { source_event, .. } => (*source_event, 2),
    });
    ChartDiff {
        format: "mania-chart-diff".into(),
        version: FORMAT_VERSION,
        source_fingerprint: fingerprint(source),
        target_fingerprint: fingerprint(target),
        changes,
    }
}

pub fn to_patch(diff: &ChartDiff) -> ChartPatch {
    ChartPatch {
        format: diff.format.clone(),
        version: diff.version,
        source_fingerprint: diff.source_fingerprint.clone(),
        target_fingerprint: diff.target_fingerprint.clone(),
        changes: diff.changes.clone(),
    }
}
pub fn encode_diff(value: &ChartDiff) -> Result<String, serde_json::Error> {
    serde_json::to_string_pretty(value)
}
pub fn decode_diff(input: &str) -> Result<ChartDiff, String> {
    if input.len() > MAX_JSON_BYTES {
        return Err("diff JSON exceeds byte limit".into());
    }
    let d: ChartDiff = serde_json::from_str(input).map_err(|e| e.to_string())?;
    validate_header(&d.format, d.version)?;
    Ok(d)
}
pub fn encode_patch(value: &ChartPatch) -> Result<String, serde_json::Error> {
    serde_json::to_string_pretty(value)
}
pub fn decode_patch(input: &str) -> Result<ChartPatch, String> {
    if input.len() > MAX_JSON_BYTES {
        return Err("patch JSON exceeds byte limit".into());
    }
    let p: ChartPatch = serde_json::from_str(input).map_err(|e| e.to_string())?;
    validate_header(&p.format, p.version)?;
    Ok(p)
}
fn validate_header(format: &str, version: u8) -> Result<(), String> {
    if format != "mania-chart-diff" || version != FORMAT_VERSION {
        Err("unsupported chart diff format or version".into())
    } else {
        Ok(())
    }
}

pub fn apply_patch(chart: &Chart, patch: &ChartPatch) -> Result<Chart, Conflict> {
    if patch.format != "mania-chart-diff" || patch.version != FORMAT_VERSION {
        return Err(Conflict {
            message: "unsupported patch format or version".into(),
        });
    }
    if fingerprint(chart) != patch.source_fingerprint {
        return Err(Conflict {
            message: "source chart fingerprint does not match patch precondition".into(),
        });
    }
    let mut replacements = std::collections::BTreeMap::new();
    let mut removed = std::collections::BTreeSet::new();
    let mut inserted = std::collections::BTreeMap::new();
    for change in &patch.changes {
        match change {
            Change::Removed { source_event, note } => {
                check(&chart.hit_objects, *source_event, *note)?;
                if !removed.insert(*source_event) {
                    return Err(Conflict {
                        message: format!("duplicate edit for source event {source_event}"),
                    });
                }
            }
            Change::Moved {
                source_event,
                from,
                to,
                ..
            }
            | Change::Transformed {
                source_event,
                from,
                to,
                ..
            } => {
                check(&chart.hit_objects, *source_event, *from)?;
                if replacements
                    .insert(*source_event, to.into_object())
                    .is_some()
                {
                    return Err(Conflict {
                        message: format!("duplicate edit for source event {source_event}"),
                    });
                }
            }
            Change::Inserted { target_event, note } => {
                if inserted.insert(*target_event, note.into_object()).is_some() {
                    return Err(Conflict {
                        message: format!("duplicate insertion at target event {target_event}"),
                    });
                }
            }
        }
    }
    if replacements.keys().any(|i| removed.contains(i)) {
        return Err(Conflict {
            message: "event cannot be both changed and removed".into(),
        });
    }
    let mut target: Vec<Option<HitObject>> =
        vec![None; chart.hit_objects.len().saturating_add(inserted.len())];
    let mut source_to_target = std::collections::BTreeMap::new();
    for (source_event, original) in chart.hit_objects.iter().enumerate() {
        if removed.contains(&source_event) {
            continue;
        }
        let obj = replacements
            .remove(&source_event)
            .unwrap_or_else(|| original.clone());
        let target_event = match patch.changes.iter().find(|c| match c {
            Change::Moved {
                source_event: i, ..
            }
            | Change::Transformed {
                source_event: i, ..
            } => *i == source_event,
            _ => false,
        }) {
            Some(Change::Moved { target_event, .. } | Change::Transformed { target_event, .. }) => {
                *target_event
            }
            _ => source_event,
        };
        if target_event >= target.len() || target[target_event].is_some() {
            return Err(Conflict {
                message: "invalid or duplicate target event provenance".into(),
            });
        }
        target[target_event] = Some(obj);
        source_to_target.insert(source_event, target_event);
    }
    for (target_event, obj) in inserted {
        if target_event >= target.len() || target[target_event].is_some() {
            return Err(Conflict {
                message: "invalid or duplicate insertion target event".into(),
            });
        }
        target[target_event] = Some(obj);
    }
    let mut out = chart.clone();
    out.hit_objects = target
        .into_iter()
        .map(|o| {
            o.ok_or_else(|| Conflict {
                message: "patch leaves a gap in target event sequence".into(),
            })
        })
        .collect::<Result<Vec<_>, _>>()?;
    if fingerprint(&out) != patch.target_fingerprint {
        return Err(Conflict {
            message: "patch result does not match target fingerprint".into(),
        });
    }
    Ok(out)
}
fn check(events: &[HitObject], index: usize, note: HitNote) -> Result<(), Conflict> {
    if events.get(index).map(HitNote::from) != Some(note) {
        Err(Conflict {
            message: format!("event precondition conflict at source event {index}"),
        })
    } else {
        Ok(())
    }
}
impl HitNote {
    fn into_object(self) -> HitObject {
        HitObject {
            time: self.time,
            end_time: self.end_time,
            column: self.lane,
            is_hold: self.hold,
        }
    }
}
fn fingerprint(chart: &Chart) -> String {
    let bytes = serde_json::to_vec(chart).unwrap_or_default();
    let mut h = 0xcbf29ce484222325u64;
    for b in bytes {
        h ^= u64::from(b);
        h = h.wrapping_mul(0x100000001b3);
    }
    format!("{h:016x}")
}

#[cfg(test)]
mod tests {
    use super::*;
    fn chart(events: &[(i64, u8, bool, i64)]) -> Chart {
        let mut c = Chart {
            keys: 4,
            ..Chart::default()
        };
        c.hit_objects = events
            .iter()
            .map(|&(time, column, is_hold, end_time)| HitObject {
                time,
                column,
                is_hold,
                end_time,
            })
            .collect();
        c
    }
    #[test]
    fn aligns_timing_and_applies_transactionally() {
        let a = chart(&[(100, 0, false, 100), (300, 1, true, 500)]);
        let b = chart(&[
            (104, 0, false, 104),
            (300, 2, true, 550),
            (700, 3, false, 700),
        ]);
        let d = diff(
            &a,
            &b,
            DiffConfig {
                timing_tolerance_ms: 5,
            },
        );
        assert!(d.changes.iter().any(|c| matches!(c, Change::Moved { .. })));
        let p = to_patch(&d);
        let result = apply_patch(&a, &p).unwrap();
        assert_eq!(fingerprint(&result), fingerprint(&b));
        let mut bad = p;
        bad.source_fingerprint = "bad".into();
        assert!(apply_patch(&a, &bad).is_err());
    }
    #[test]
    fn bounded_versioned_json_round_trip() {
        let d = diff(&chart(&[]), &chart(&[]), DiffConfig::default());
        assert_eq!(decode_diff(&encode_diff(&d).unwrap()).unwrap(), d);
        assert!(decode_patch(&"x".repeat(MAX_JSON_BYTES + 1)).is_err());
    }
}
