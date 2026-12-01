use serde::{Deserialize, Serialize};

/// An input event with a zero-based lane and integer millisecond timestamp.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChartEvent {
    pub time_ms: i64,
    pub lane: u8,
    pub kind: u8,
}

/// Bounds applied independently to the start and end of a time range.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TimeRange {
    pub start_ms: i64,
    pub end_ms: i64,
    pub include_start: bool,
    pub include_end: bool,
}

impl TimeRange {
    pub const fn inclusive(start_ms: i64, end_ms: i64) -> Self {
        Self {
            start_ms,
            end_ms,
            include_start: true,
            include_end: true,
        }
    }

    pub const fn exclusive(start_ms: i64, end_ms: i64) -> Self {
        Self {
            start_ms,
            end_ms,
            include_start: false,
            include_end: false,
        }
    }
}

/// Compact structure-of-arrays index. Global event positions retain source order
/// for equal timestamps. Lane offsets address sorted positions in `lane_order`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct EventIndex {
    lane_count: u8,
    times_ms: Vec<i64>,
    lanes: Vec<u8>,
    kinds: Vec<u8>,
    lane_offsets: Vec<usize>,
    lane_order: Vec<u32>,
}

impl EventIndex {
    /// Build a time-ordered index, preserving input order at equal timestamps.
    pub fn build(events: &[ChartEvent], lane_count: u8) -> Result<Self, &'static str> {
        if lane_count == 0 {
            return Err("lane count must be positive");
        }
        if events.len() > u32::MAX as usize {
            return Err("event count exceeds compact index capacity");
        }
        for event in events {
            if event.time_ms < 0 || event.lane >= lane_count {
                return Err("event has invalid time or lane");
            }
        }
        let mut order: Vec<u32> = (0..events.len() as u32).collect();
        order.sort_by_key(|&index| (events[index as usize].time_ms, index));
        let mut times_ms = Vec::with_capacity(events.len());
        let mut lanes = Vec::with_capacity(events.len());
        let mut kinds = Vec::with_capacity(events.len());
        for index in order {
            let event = events[index as usize];
            times_ms.push(event.time_ms);
            lanes.push(event.lane);
            kinds.push(event.kind);
        }
        let mut counts = vec![0usize; usize::from(lane_count)];
        for &lane in &lanes {
            counts[usize::from(lane)] += 1;
        }
        let mut lane_offsets = Vec::with_capacity(counts.len() + 1);
        lane_offsets.push(0);
        for count in counts {
            lane_offsets.push(lane_offsets.last().copied().unwrap() + count);
        }
        let mut cursors = lane_offsets[..lane_offsets.len() - 1].to_vec();
        let mut lane_order = vec![0u32; events.len()];
        for (position, &lane) in lanes.iter().enumerate() {
            let cursor = &mut cursors[usize::from(lane)];
            lane_order[*cursor] = position as u32;
            *cursor += 1;
        }
        Ok(Self {
            lane_count,
            times_ms,
            lanes,
            kinds,
            lane_offsets,
            lane_order,
        })
    }

    pub fn len(&self) -> usize {
        self.times_ms.len()
    }
    pub fn is_empty(&self) -> bool {
        self.times_ms.is_empty()
    }
    pub fn lane_count(&self) -> u8 {
        self.lane_count
    }

    /// Query returns global positions in stable timestamp order. A lane filter
    /// uses the compact lane posting list, then results are restored globally.
    pub fn query(&self, range: TimeRange, lane: Option<u8>) -> Result<Vec<u32>, &'static str> {
        if range.start_ms > range.end_ms {
            return Err("range start exceeds range end");
        }
        if lane.is_some_and(|value| value >= self.lane_count) {
            return Err("lane filter is out of range");
        }
        let (first, last) = bounds(&self.times_ms, range);
        let mut result = Vec::new();
        if let Some(lane) = lane {
            let lane_index = usize::from(lane);
            for &position in
                &self.lane_order[self.lane_offsets[lane_index]..self.lane_offsets[lane_index + 1]]
            {
                let position = position as usize;
                if position >= first && position < last {
                    result.push(position as u32);
                }
            }
            result.sort_unstable();
        } else {
            result.extend((first..last).map(|position| position as u32));
        }
        Ok(result)
    }

    pub fn event_at(&self, position: u32) -> Option<ChartEvent> {
        let position = position as usize;
        Some(ChartEvent {
            time_ms: *self.times_ms.get(position)?,
            lane: *self.lanes.get(position)?,
            kind: *self.kinds.get(position)?,
        })
    }
}

fn bounds(times: &[i64], range: TimeRange) -> (usize, usize) {
    let first = if range.include_start {
        times.partition_point(|&time| time < range.start_ms)
    } else {
        times.partition_point(|&time| time <= range.start_ms)
    };
    let last = if range.include_end {
        times.partition_point(|&time| time <= range.end_ms)
    } else {
        times.partition_point(|&time| time < range.end_ms)
    };
    (first, last.max(first))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preserves_ties_and_applies_range_and_lane_bounds() {
        let input = [
            ChartEvent {
                time_ms: 10,
                lane: 1,
                kind: 3,
            },
            ChartEvent {
                time_ms: 10,
                lane: 0,
                kind: 2,
            },
            ChartEvent {
                time_ms: 20,
                lane: 1,
                kind: 1,
            },
            ChartEvent {
                time_ms: 30,
                lane: 0,
                kind: 4,
            },
        ];
        let index = EventIndex::build(&input, 2).unwrap();
        assert_eq!(index.event_at(0), Some(input[0]));
        assert_eq!(index.event_at(1), Some(input[1]));
        assert_eq!(
            index.query(TimeRange::inclusive(10, 20), None).unwrap(),
            vec![0, 1, 2]
        );
        assert_eq!(
            index.query(TimeRange::exclusive(10, 30), Some(0)).unwrap(),
            Vec::<u32>::new()
        );
        assert_eq!(
            index
                .query(
                    TimeRange {
                        start_ms: 10,
                        end_ms: 30,
                        include_start: false,
                        include_end: true
                    },
                    Some(0)
                )
                .unwrap(),
            vec![3]
        );
    }

    #[test]
    fn validates_inputs_and_empty_ranges() {
        assert!(EventIndex::build(&[], 0).is_err());
        assert!(EventIndex::build(
            &[ChartEvent {
                time_ms: -1,
                lane: 0,
                kind: 0
            }],
            1
        )
        .is_err());
        let index = EventIndex::build(&[], 1).unwrap();
        assert!(index.query(TimeRange::inclusive(3, 2), None).is_err());
        assert!(index.is_empty());
    }
}
