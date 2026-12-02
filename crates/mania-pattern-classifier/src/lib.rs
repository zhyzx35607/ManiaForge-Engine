use mania_parser::{Chart, HitObject};
use serde::{Deserialize, Serialize};

pub mod fixtures;
/// Bounded temporal feature extraction and rule-based pattern classification.
pub mod temporal;
pub mod windowed;

pub const SCHEMA_VERSION: u8 = 1;
const HASH_VERSION: &str = "mania-section-v1";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum PatternKind {
    Tap,
    Roll,
    Jack,
    ChordStream,
    HandTransition,
    Mixed,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Config {
    pub max_region_ms: i64,
    pub max_region_events: usize,
    pub max_transition_ms: i64,
    pub max_lane_step: u8,
    pub jack_min_notes: usize,
    pub roll_min_transitions: usize,
}
impl Default for Config {
    fn default() -> Self {
        Self {
            max_region_ms: 1_000,
            max_region_events: 64,
            max_transition_ms: 250,
            max_lane_step: 2,
            jack_min_notes: 3,
            roll_min_transitions: 3,
        }
    }
}
impl Config {
    pub fn validate(&self) -> Result<(), &'static str> {
        if self.max_region_ms <= 0
            || self.max_transition_ms <= 0
            || self.max_region_events == 0
            || self.jack_min_notes < 2
            || self.roll_min_transitions == 0
            || self.max_lane_step == 0
        {
            return Err("region, transition, lane-step, and pattern thresholds must be positive (jack_min_notes >= 2)");
        }
        Ok(())
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Evidence {
    pub event_count: usize,
    pub distinct_lanes: usize,
    pub repeated_lane_ratio: f64,
    pub lane_transitions: usize,
    pub hand_transitions: usize,
    pub mean_spacing_ms: f64,
    pub chord_events: usize,
    pub rule: String,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Section {
    pub event_range: [usize; 2],
    pub start_time: i64,
    pub end_time: i64,
    pub kind: PatternKind,
    pub features: Evidence,
    pub fingerprint: String,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Classification {
    pub schema_version: u8,
    pub fingerprint_semantics: String,
    pub sections: Vec<Section>,
}

/// Segments sorted chart events into bounded regions. Simultaneous notes stay in one region.
pub fn classify(chart: &Chart, config: &Config) -> Result<Classification, &'static str> {
    config.validate()?;
    let events = &chart.hit_objects;
    let mut sections = Vec::new();
    let mut start = 0;
    while start < events.len() {
        let mut end = start + 1;
        while end < events.len() {
            let elapsed = events[end].time.saturating_sub(events[start].time);
            if events[end].time != events[end - 1].time
                && (elapsed > config.max_region_ms
                    || end - start >= config.max_region_events
                    || events[end].time.saturating_sub(events[end - 1].time)
                        > config.max_transition_ms)
            {
                break;
            }
            end += 1;
        }
        let slice = &events[start..end];
        let features = features(slice);
        let kind = label(slice, &features, config);
        sections.push(Section {
            event_range: [start, end],
            start_time: slice[0].time,
            end_time: slice[slice.len() - 1].time,
            kind,
            features,
            fingerprint: fingerprint(slice),
        });
        start = end;
    }
    Ok(Classification { schema_version: SCHEMA_VERSION, fingerprint_semantics: "v1: absolute offset removed; lanes ranked by first occurrence; relative millisecond gaps and hold durations retained; event ordering canonicalized by (time, normalized lane, hold)".into(), sections })
}

fn features(events: &[HitObject]) -> Evidence {
    let lanes = canonical_lanes(events);
    let max_lane = events
        .iter()
        .fold((0u8, 0usize), |(lane, n), e| {
            let count = events.iter().filter(|x| x.column == e.column).count();
            if count > n {
                (e.column, count)
            } else {
                (lane, n)
            }
        })
        .1;
    let lane_transitions = events
        .windows(2)
        .filter(|w| w[0].column != w[1].column)
        .count();
    let midpoint = lanes.len().div_ceil(2);
    let hand = |lane: u8| lanes.iter().position(|x| *x == lane).unwrap_or(0) < midpoint;
    let hand_transitions = events
        .windows(2)
        .filter(|w| hand(w[0].column) != hand(w[1].column))
        .count();
    let chord_events = events.windows(2).filter(|w| w[0].time == w[1].time).count();
    let duration = events.last().unwrap().time.saturating_sub(events[0].time);
    let rule = format!("{} events; {} distinct lanes; repeated-lane ratio {:.3}; {} lane transitions; {} hand transitions; {} chord continuations", events.len(), lanes.len(), max_lane as f64 / events.len() as f64, lane_transitions, hand_transitions, chord_events);
    Evidence {
        event_count: events.len(),
        distinct_lanes: lanes.len(),
        repeated_lane_ratio: max_lane as f64 / events.len() as f64,
        lane_transitions,
        hand_transitions,
        mean_spacing_ms: if events.len() > 1 {
            duration as f64 / (events.len() - 1) as f64
        } else {
            0.0
        },
        chord_events,
        rule,
    }
}
fn label(events: &[HitObject], f: &Evidence, c: &Config) -> PatternKind {
    if events.len() == 1 {
        PatternKind::Tap
    } else if f.distinct_lanes == 1 && events.len() >= c.jack_min_notes {
        PatternKind::Jack
    } else if f.lane_transitions >= c.roll_min_transitions && f.repeated_lane_ratio < 0.6 {
        PatternKind::Roll
    } else if f.chord_events > 0 {
        PatternKind::ChordStream
    } else if f.hand_transitions > 0 {
        PatternKind::HandTransition
    } else {
        PatternKind::Mixed
    }
}

/// FNV-1a 64-bit digest over canonical events. No randomized hasher or platform-endian bytes.
pub fn fingerprint(events: &[HitObject]) -> String {
    let lanes = canonical_lanes(events);
    let normalized: Vec<_> = events
        .iter()
        .map(|e| {
            (
                e.time.saturating_sub(events.first().map_or(0, |x| x.time)),
                lanes.iter().position(|x| *x == e.column).unwrap_or(0) as u8,
                e.end_time.saturating_sub(e.time).max(0),
                e.is_hold,
            )
        })
        .collect();
    let mut canonical = normalized;
    canonical.sort_unstable();
    let mut hash = 0xcbf29ce484222325u64;
    for byte in HASH_VERSION
        .bytes()
        .chain(canonical.iter().flat_map(|(t, l, d, h)| {
            t.to_le_bytes()
                .into_iter()
                .chain([*l])
                .chain(d.to_le_bytes())
                .chain([u8::from(*h)])
        }))
    {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(0x100000001b3);
    }
    format!("{HASH_VERSION}:{hash:016x}")
}

fn canonical_lanes(events: &[HitObject]) -> Vec<u8> {
    let mut lanes = Vec::new();
    for event in events {
        if !lanes.contains(&event.column) {
            lanes.push(event.column);
        }
    }
    lanes
}

pub fn compare_fingerprints(a: &str, b: &str) -> bool {
    a == b
}

#[cfg(test)]
mod tests {
    use super::*;
    fn chart(events: Vec<HitObject>) -> Chart {
        Chart {
            keys: 4,
            hit_objects: events,
            ..Chart::default()
        }
    }
    fn note(t: i64, l: u8) -> HitObject {
        HitObject {
            time: t,
            end_time: t,
            column: l,
            is_hold: false,
        }
    }
    #[test]
    fn segmentation_is_bounded_explainable_and_deterministic() {
        let c = chart(vec![
            note(0, 0),
            note(100, 0),
            note(200, 1),
            note(300, 2),
            note(1_000, 3),
        ]);
        let result = classify(&c, &Config::default()).unwrap();
        assert!(result
            .sections
            .iter()
            .all(|s| s.event_range[1] - s.event_range[0] <= 64));
        assert!(result
            .sections
            .iter()
            .any(|s| s.kind == PatternKind::HandTransition));
        assert_eq!(
            serde_json::to_vec(&result).unwrap(),
            serde_json::to_vec(&classify(&c, &Config::default()).unwrap()).unwrap()
        );
        assert!(!result.sections[0].features.rule.is_empty());
    }
    #[test]
    fn fingerprint_ignores_offset_and_lane_names_but_keeps_spacing() {
        let a = vec![note(0, 0), note(90, 1), note(210, 0)];
        let b = vec![note(900, 3), note(990, 2), note(1_110, 3)];
        let c = vec![note(900, 3), note(1_000, 2), note(1_110, 3)];
        assert_eq!(fingerprint(&a), fingerprint(&b));
        assert_ne!(fingerprint(&a), fingerprint(&c));
    }
    #[test]
    fn sparse_and_simultaneous_events_are_safe() {
        let c = chart(vec![note(5, 0), note(5, 1), note(9_000, 3)]);
        let out = classify(&c, &Config::default()).unwrap();
        assert_eq!(out.sections.len(), 2);
        assert_eq!(out.sections[0].kind, PatternKind::ChordStream);
        assert_eq!(out.sections[1].kind, PatternKind::Tap);
    }
}
