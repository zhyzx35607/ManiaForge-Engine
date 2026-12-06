use serde::{Deserialize, Serialize};
use std::{env, fmt, fs, io, path::PathBuf};

/// User timing settings shared by the calibration tool and judgment runtime.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct TimingPreferences {
    pub schema_version: u32,
    /// Input correction in milliseconds: a positive value means key events were measured late,
    /// so judgment subtracts it from input-event time. It never shifts chart notes or timing points.
    pub timing_offset_ms: f64,
    /// The value replaced by the last calibration save.
    pub previous_timing_offset_ms: f64,
}

impl Default for TimingPreferences {
    fn default() -> Self {
        Self {
            schema_version: 1,
            timing_offset_ms: 0.0,
            previous_timing_offset_ms: 0.0,
        }
    }
}

impl TimingPreferences {
    pub fn validate(&self) -> Result<(), &'static str> {
        if self.schema_version != 1 {
            return Err("unsupported timing preference schema_version");
        }
        if !self.timing_offset_ms.is_finite() || !self.previous_timing_offset_ms.is_finite() {
            return Err("timing offsets must be finite milliseconds");
        }
        Ok(())
    }
}

/// Resolves the file shared with the local input-calibration tool and judgment runner.
pub fn preferences_path() -> Result<PathBuf, env::VarError> {
    if let Some(path) = env::var_os("MANIAFORGE_SETTINGS_PATH").filter(|path| !path.is_empty()) {
        return Ok(PathBuf::from(path));
    }
    if let Some(root) = env::var_os("XDG_CONFIG_HOME").filter(|root| !root.is_empty()) {
        return Ok(PathBuf::from(root).join("maniaforge/settings.json"));
    }
    if let Some(root) = env::var_os("APPDATA").filter(|root| !root.is_empty()) {
        return Ok(PathBuf::from(root).join("ManiaForge/settings.json"));
    }
    env::var_os("HOME")
        .filter(|root| !root.is_empty())
        .map(|root| PathBuf::from(root).join(".config/maniaforge/settings.json"))
        .ok_or(env::VarError::NotPresent)
}

pub fn load_preferences() -> Result<TimingPreferences, Box<dyn std::error::Error>> {
    let path = preferences_path()?;
    let preferences = match fs::read(&path) {
        Ok(bytes) => serde_json::from_slice(&bytes)?,
        Err(error) if error.kind() == io::ErrorKind::NotFound => TimingPreferences::default(),
        Err(error) => return Err(error.into()),
    };
    preferences.validate()?;
    Ok(preferences)
}

/// Stable input ordering is retained for points at the same timestamp.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum TimingPoint {
    /// Establishes a beat length in milliseconds per beat.
    Tempo { time_ms: f64, beat_length_ms: f64 },
    /// Inherited points change scroll velocity only; they do not alter the beat clock.
    Inherited { time_ms: f64, multiplier: f64 },
    /// A global time adjustment. This affects conversions uniformly and is not an event.
    GlobalOffset { offset_ms: f64 },
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Diagnostic {
    pub code: &'static str,
    pub point_index: Option<usize>,
    pub message: String,
    pub suggestion: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct BuildError(pub Vec<Diagnostic>);

impl fmt::Display for BuildError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for (i, diagnostic) in self.0.iter().enumerate() {
            if i > 0 {
                writeln!(f)?;
            }
            write!(
                f,
                "{}: {} ({})",
                diagnostic.code, diagnostic.message, diagnostic.suggestion
            )?;
        }
        Ok(())
    }
}
impl std::error::Error for BuildError {}

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct Segment {
    pub start_beat: f64,
    pub start_time_ms: f64,
    pub beat_length_ms: f64,
}

/// A piecewise-constant beat clock. At a tempo boundary, the new tempo applies at
/// the boundary itself; inverse conversion follows the same right-continuous rule.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct TimingMap {
    offset_ms: f64,
    segments: Vec<Segment>,
}

impl TimingMap {
    pub fn build(points: &[TimingPoint]) -> Result<Self, BuildError> {
        let mut errors = Vec::new();
        let mut offset = 0.0;
        let mut offset_seen = false;
        let mut events = Vec::new();
        for (index, point) in points.iter().copied().enumerate() {
            match point {
                TimingPoint::GlobalOffset { offset_ms } => {
                    if !offset_ms.is_finite() {
                        errors.push(diag(
                            "invalid-offset",
                            Some(index),
                            "Global offset must be finite",
                            "Use a finite offset in milliseconds.",
                        ));
                    } else if offset_seen {
                        errors.push(diag(
                            "ambiguous-offset",
                            Some(index),
                            "More than one global offset was supplied",
                            "Provide exactly one global offset.",
                        ));
                    } else {
                        offset = offset_ms;
                        offset_seen = true;
                    }
                }
                TimingPoint::Tempo {
                    time_ms,
                    beat_length_ms,
                } => {
                    if !time_ms.is_finite() || !beat_length_ms.is_finite() || beat_length_ms <= 0.0
                    {
                        errors.push(diag(
                            "invalid-tempo",
                            Some(index),
                            "Tempo point needs a finite time and positive finite beat length",
                            "Set beat_length_ms to a positive milliseconds-per-beat value.",
                        ));
                    } else {
                        events.push((time_ms, index, beat_length_ms));
                    }
                }
                TimingPoint::Inherited {
                    time_ms,
                    multiplier,
                } => {
                    if !time_ms.is_finite() || !multiplier.is_finite() || multiplier <= 0.0 {
                        errors.push(diag("invalid-inherited", Some(index), "Inherited point needs a finite time and positive finite multiplier", "Set multiplier to a positive finite value; inherited points do not change tempo."));
                    }
                }
            }
        }
        events.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
        for pair in events.windows(2) {
            if pair[0].0 == pair[1].0 {
                errors.push(diag(
                    "ambiguous-tempo-boundary",
                    Some(pair[1].1),
                    "Multiple tempo points share a timestamp",
                    "Keep one tempo point per timestamp or resolve the intended precedence.",
                ));
            }
        }
        if events.is_empty() {
            errors.push(diag(
                "missing-tempo",
                None,
                "No tempo point was supplied",
                "Add a tempo point; the map needs an initial beat length.",
            ));
        }
        if !errors.is_empty() {
            return Err(BuildError(errors));
        }

        let mut segments = Vec::with_capacity(events.len());
        let mut beat = 0.0;
        let mut prev_time = events[0].0;
        for (n, (time, _, length)) in events.iter().copied().enumerate() {
            if n > 0 {
                beat += (time - prev_time) / events[n - 1].2;
            }
            segments.push(Segment {
                start_beat: beat,
                start_time_ms: time + offset,
                beat_length_ms: length,
            });
            prev_time = time;
        }
        Ok(Self {
            offset_ms: offset,
            segments,
        })
    }

    pub fn segments(&self) -> &[Segment] {
        &self.segments
    }
    pub fn offset_ms(&self) -> f64 {
        self.offset_ms
    }

    /// Converts beats to milliseconds. Before the first tempo point, its tempo extends backward.
    pub fn beat_to_time(&self, beat: f64) -> Option<f64> {
        if !beat.is_finite() {
            return None;
        }
        let index = self
            .segments
            .partition_point(|s| s.start_beat <= beat)
            .saturating_sub(1);
        let segment = self.segments.get(index)?;
        Some(segment.start_time_ms + (beat - segment.start_beat) * segment.beat_length_ms)
    }

    /// Converts milliseconds to beats. Before the first tempo point, its tempo extends backward.
    pub fn time_to_beat(&self, time_ms: f64) -> Option<f64> {
        if !time_ms.is_finite() {
            return None;
        }
        let index = self
            .segments
            .partition_point(|s| s.start_time_ms <= time_ms)
            .saturating_sub(1);
        let segment = self.segments.get(index)?;
        Some(segment.start_beat + (time_ms - segment.start_time_ms) / segment.beat_length_ms)
    }
}

fn diag(
    code: &'static str,
    point_index: Option<usize>,
    message: &str,
    suggestion: &str,
) -> Diagnostic {
    Diagnostic {
        code,
        point_index,
        message: message.into(),
        suggestion: suggestion.into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn example() -> TimingMap {
        TimingMap::build(&[
            TimingPoint::Tempo {
                time_ms: 1000.0,
                beat_length_ms: 500.0,
            },
            TimingPoint::Inherited {
                time_ms: 1750.0,
                multiplier: 1.5,
            },
            TimingPoint::Tempo {
                time_ms: 2000.0,
                beat_length_ms: 250.0,
            },
            TimingPoint::GlobalOffset { offset_ms: 100.0 },
        ])
        .unwrap()
    }

    #[test]
    fn converts_across_tempo_changes_and_offset() {
        let map = example();
        assert_eq!(map.beat_to_time(0.0), Some(1100.0));
        assert_eq!(map.beat_to_time(2.0), Some(2100.0));
        assert_eq!(map.beat_to_time(3.0), Some(2350.0));
        for beat in [-2.0, 0.0, 1.5, 2.0, 2.5, 8.0] {
            let time = map.beat_to_time(beat).unwrap();
            assert!((map.time_to_beat(time).unwrap() - beat).abs() < 1e-10);
        }
    }

    #[test]
    fn validates_ambiguous_and_malformed_sequences() {
        let error = TimingMap::build(&[
            TimingPoint::Tempo {
                time_ms: 0.0,
                beat_length_ms: 0.0,
            },
            TimingPoint::Tempo {
                time_ms: 10.0,
                beat_length_ms: 400.0,
            },
            TimingPoint::Tempo {
                time_ms: 10.0,
                beat_length_ms: 300.0,
            },
        ])
        .unwrap_err();
        assert!(error.0.iter().any(|d| d.code == "invalid-tempo"));
        assert!(error.0.iter().any(|d| d.code == "ambiguous-tempo-boundary"));
    }
}
