use mania_parser::{Chart, HitObject, Metadata, TimingPoint};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Onset {
    pub time_ms: i64,
    #[serde(default = "default_strength")]
    pub strength: f64,
}

fn default_strength() -> f64 {
    1.0
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct GenerationProfile {
    pub lanes: u8,
    pub seed: u64,
    pub beat_length_ms: f64,
    #[serde(default)]
    pub start_ms: i64,
    pub beats: usize,
    #[serde(default = "default_subdivision")]
    pub subdivision: u8,
    pub target_notes_per_beat: f64,
    pub max_notes_per_beat: usize,
    #[serde(default)]
    pub minimum_spacing_ms: u32,
    #[serde(default = "default_difficulty")]
    pub difficulty: f64,
    #[serde(default = "default_patterns")]
    pub allowed_patterns: Vec<Pattern>,
}

fn default_subdivision() -> u8 {
    4
}
fn default_difficulty() -> f64 {
    0.5
}
fn default_patterns() -> Vec<Pattern> {
    vec![Pattern::Single, Pattern::Chord]
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Pattern {
    Single,
    Chord,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Request {
    pub profile: GenerationProfile,
    pub onsets: Vec<Onset>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Decision {
    pub time_ms: i64,
    pub pattern: Pattern,
    pub placed_lanes: Vec<u8>,
    pub reason: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Diagnostics {
    pub seed: u64,
    pub input_onsets: usize,
    pub notes: usize,
    pub density_per_beat: f64,
    pub difficulty: f64,
    pub decisions: Vec<Decision>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Output {
    pub chart: Chart,
    pub diagnostics: Diagnostics,
}

impl GenerationProfile {
    pub fn validate(&self) -> Result<(), String> {
        if !(1..=18).contains(&self.lanes) {
            return Err("lanes must be between 1 and 18".into());
        }
        if !self.beat_length_ms.is_finite()
            || self.beat_length_ms <= 0.0
            || self.beats == 0
            || self.subdivision == 0
        {
            return Err(
                "timing grid needs positive finite beat length, beats, and subdivision".into(),
            );
        }
        if !self.difficulty.is_finite() || !(0.0..=1.0).contains(&self.difficulty) {
            return Err("difficulty must be between zero and one".into());
        }
        if !self.target_notes_per_beat.is_finite()
            || self.target_notes_per_beat < 0.0
            || self.target_notes_per_beat > self.max_notes_per_beat as f64
        {
            return Err(
                "target density must be finite, nonnegative, and at most max_notes_per_beat".into(),
            );
        }
        if self.max_notes_per_beat > usize::from(self.lanes) {
            return Err("max_notes_per_beat cannot exceed lane count".into());
        }
        if self.allowed_patterns.is_empty() {
            return Err("at least one pattern must be allowed".into());
        }
        Ok(())
    }
}

pub fn generate(request: &Request) -> Result<Output, String> {
    let profile = &request.profile;
    profile.validate()?;
    if request
        .onsets
        .iter()
        .any(|o| !o.strength.is_finite() || o.strength < 0.0)
    {
        return Err("onset strengths must be finite and nonnegative".into());
    }
    let grid_len = (profile.beats as f64 * profile.beat_length_ms).round();
    if grid_len > i64::MAX as f64 {
        return Err("timing grid exceeds supported timestamp range".into());
    }
    let end = profile.start_ms.saturating_add(grid_len as i64);
    let mut events = request
        .onsets
        .iter()
        .filter(|o| o.time_ms >= profile.start_ms && o.time_ms < end)
        .cloned()
        .collect::<Vec<_>>();
    events.sort_by_key(|o| o.time_ms);
    let mut rng = Rng(profile.seed);
    let mut notes = Vec::new();
    let mut decisions = Vec::new();
    let beat_ms = profile.beat_length_ms.round().max(1.0) as i64;
    let desired_total = (profile.target_notes_per_beat * profile.beats as f64).round() as usize;
    for onset in events {
        let relative_tick = ((onset.time_ms - profile.start_ms) as f64 / profile.beat_length_ms
            * f64::from(profile.subdivision))
        .round();
        let snapped = profile.start_ms.saturating_add(
            (relative_tick * profile.beat_length_ms / f64::from(profile.subdivision)).round()
                as i64,
        );
        let pattern = profile.allowed_patterns[rng.index(profile.allowed_patterns.len())];
        let cap = if pattern == Pattern::Chord && profile.lanes > 1 {
            2
        } else {
            1
        };
        let strength_factor = onset.strength.min(2.0) / 2.0;
        if strength_factor < 1.0 - profile.difficulty
            && rng.unit() > (0.25 + profile.difficulty * 0.75)
        {
            decisions.push(Decision {
                time_ms: snapped,
                pattern,
                placed_lanes: vec![],
                reason: "onset below difficulty threshold".into(),
            });
            continue;
        }
        let in_beat = notes
            .iter()
            .filter(|n: &&HitObject| n.time >= snapped.saturating_sub(beat_ms) && n.time <= snapped)
            .count();
        if notes.len() >= desired_total || in_beat >= profile.max_notes_per_beat {
            decisions.push(Decision {
                time_ms: snapped,
                pattern,
                placed_lanes: vec![],
                reason: "density limit reached".into(),
            });
            continue;
        }
        if notes
            .iter()
            .any(|n: &HitObject| n.time.abs_diff(snapped) < u64::from(profile.minimum_spacing_ms))
        {
            decisions.push(Decision {
                time_ms: snapped,
                pattern,
                placed_lanes: vec![],
                reason: "minimum spacing".into(),
            });
            continue;
        }
        let count = cap
            .min(profile.max_notes_per_beat.saturating_sub(in_beat))
            .min(desired_total.saturating_sub(notes.len()));
        let mut lane_order = (0..profile.lanes)
            .filter(|lane| {
                !notes
                    .iter()
                    .any(|note| note.time == snapped && note.column == *lane)
            })
            .map(|lane| (lane, rng.next()))
            .collect::<Vec<_>>();
        lane_order.sort_by_key(|(lane, rank)| {
            (notes.iter().filter(|n| n.column == *lane).count(), *rank)
        });
        let chosen = lane_order
            .into_iter()
            .take(count)
            .map(|(lane, _)| lane)
            .collect::<Vec<_>>();
        for lane in &chosen {
            notes.push(HitObject {
                time: snapped,
                end_time: snapped,
                column: *lane,
                is_hold: false,
            });
        }
        decisions.push(Decision {
            time_ms: snapped,
            pattern,
            placed_lanes: chosen,
            reason: "placed on nearest timing-grid tick".into(),
        });
    }
    notes.sort_by_key(|n| (n.time, n.column));
    let chart = Chart {
        version: 14,
        keys: profile.lanes,
        metadata: Metadata {
            title: "Procedurally Generated".into(),
            artist: String::new(),
            creator: "ManiaForge".into(),
            version: format!("seed-{}", profile.seed),
            source: String::new(),
        },
        timing_points: vec![TimingPoint {
            time: profile.start_ms as f64,
            beat_length: profile.beat_length_ms,
            uninherited: true,
        }],
        hit_objects: notes,
        warnings: vec![],
    };
    let density_per_beat = chart.hit_objects.len() as f64 / profile.beats as f64;
    let difficulty = if chart.hit_objects.len() < 2 {
        0.0
    } else {
        chart
            .hit_objects
            .windows(2)
            .map(|w| 1000.0 / w[0].time.abs_diff(w[1].time).max(1) as f64)
            .sum::<f64>()
            / (chart.hit_objects.len() - 1) as f64
    };
    Ok(Output {
        diagnostics: Diagnostics {
            seed: profile.seed,
            input_onsets: request.onsets.len(),
            notes: chart.hit_objects.len(),
            density_per_beat,
            difficulty,
            decisions,
        },
        chart,
    })
}

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e3779b97f4a7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d049bb133111eb);
        z ^ (z >> 31)
    }
    fn unit(&mut self) -> f64 {
        (self.next() >> 11) as f64 / ((1_u64 << 53) as f64)
    }
    fn index(&mut self, upper: usize) -> usize {
        (self.next() % upper as u64) as usize
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn request() -> Request {
        Request {
            profile: GenerationProfile {
                lanes: 4,
                seed: 73,
                beat_length_ms: 500.0,
                start_ms: 0,
                beats: 4,
                subdivision: 4,
                target_notes_per_beat: 1.0,
                max_notes_per_beat: 2,
                minimum_spacing_ms: 100,
                difficulty: 0.8,
                allowed_patterns: vec![Pattern::Single, Pattern::Chord],
            },
            onsets: (0..16)
                .map(|i| Onset {
                    time_ms: i * 125,
                    strength: 1.0,
                })
                .collect(),
        }
    }
    #[test]
    fn seeded_output_obeys_lane_grid_spacing_and_density() {
        let request = request();
        let a = generate(&request).unwrap();
        let b = generate(&request).unwrap();
        assert_eq!(
            serde_json::to_vec(&a).unwrap(),
            serde_json::to_vec(&b).unwrap()
        );
        assert!(a
            .chart
            .hit_objects
            .iter()
            .all(|n| n.column < 4 && n.time % 125 == 0));
        assert!(a.chart.hit_objects.len() <= 8);
        assert!(a
            .chart
            .hit_objects
            .windows(2)
            .all(|w| w[1].time == w[0].time || w[1].time - w[0].time >= 100));
    }
    #[test]
    fn rejects_infeasible_profiles_and_invalid_events() {
        let mut infeasible_request = request();
        infeasible_request.profile.target_notes_per_beat = 3.0;
        assert!(generate(&infeasible_request)
            .unwrap_err()
            .contains("target density"));
        let mut invalid_event_request = request();
        invalid_event_request.onsets[0].strength = f64::NAN;
        assert!(generate(&invalid_event_request)
            .unwrap_err()
            .contains("onset strengths"));
    }
}
