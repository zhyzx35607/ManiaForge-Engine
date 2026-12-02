use mania_parser::Chart;
use serde::{Deserialize, Serialize};

/// Upper bound for charts accepted by the analysis APIs.
pub const MAX_CHART_EVENTS: usize = 1_000_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ChartEvent {
    Note {
        time_ms: i64,
        lane: u8,
    },
    Hold {
        start_ms: i64,
        end_ms: i64,
        lane: u8,
    },
}

impl ChartEvent {
    pub fn start_ms(&self) -> i64 {
        match *self {
            Self::Note { time_ms, .. } => time_ms,
            Self::Hold { start_ms, .. } => start_ms,
        }
    }

    pub fn lane(&self) -> u8 {
        match *self {
            Self::Note { lane, .. } | Self::Hold { lane, .. } => lane,
        }
    }

    pub fn end_ms(&self) -> i64 {
        match *self {
            Self::Note { time_ms, .. } => time_ms,
            Self::Hold { end_ms, .. } => end_ms,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct EventChart {
    pub lanes: u8,
    pub events: Vec<ChartEvent>,
}

impl EventChart {
    pub fn validate(&self) -> Result<(), String> {
        if !(1..=18).contains(&self.lanes) {
            return Err("lane count must be between 1 and 18".into());
        }
        if self.events.len() > MAX_CHART_EVENTS {
            return Err(format!("chart exceeds {MAX_CHART_EVENTS} event limit"));
        }
        let mut ordered: Vec<&ChartEvent> = self.events.iter().collect();
        ordered.sort_by_key(|event| (event.start_ms(), event.lane(), event.end_ms()));
        let mut lane_busy_until = vec![-1_i64; usize::from(self.lanes)];
        let mut lane_last_start = vec![None::<i64>; usize::from(self.lanes)];
        for event in ordered {
            let start = event.start_ms();
            let end = event.end_ms();
            let lane = usize::from(event.lane());
            if start < 0 || event.lane() >= self.lanes || end < start {
                return Err("event has an invalid time, interval, or lane".into());
            }
            if matches!(event, ChartEvent::Hold { .. }) && end <= start {
                return Err("hold intervals must have positive duration".into());
            }
            if start < lane_busy_until[lane] || lane_last_start[lane] == Some(start) {
                return Err("events overlap on the same lane".into());
            }
            lane_busy_until[lane] = end;
            lane_last_start[lane] = Some(start);
        }
        Ok(())
    }

    /// Adapt parser objects into the versioned event engine input, rejecting malformed
    /// note representations before analysis.
    pub fn from_chart(chart: &Chart) -> Result<Self, String> {
        if !(1..=18).contains(&chart.keys) {
            return Err("lane count must be between 1 and 18".into());
        }
        let events = chart
            .hit_objects
            .iter()
            .map(|object| -> Result<ChartEvent, String> {
                if object.is_hold {
                    Ok(ChartEvent::Hold {
                        start_ms: object.time,
                        end_ms: object.end_time,
                        lane: object.column,
                    })
                } else {
                    if object.end_time != object.time {
                        return Err("tap note has unsupported duration".into());
                    }
                    Ok(ChartEvent::Note {
                        time_ms: object.time,
                        lane: object.column,
                    })
                }
            })
            .collect::<Result<Vec<_>, _>>()?;
        let adapted = Self {
            lanes: chart.keys,
            events,
        };
        adapted.validate()?;
        Ok(adapted)
    }
}
