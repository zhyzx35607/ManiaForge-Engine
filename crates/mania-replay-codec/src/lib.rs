use serde::{Deserialize, Serialize};
use std::fmt;

pub const VERSION: u8 = 1;
pub const MAX_METADATA_BYTES: usize = 4096;
pub const MAX_EVENTS: usize = 1_000_000;
pub const MAX_LANE: u8 = 17;
const MAGIC: &[u8; 4] = b"MFRC";

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct Replay {
    pub lanes: u8,
    pub metadata: Vec<u8>,
    pub events: Vec<Event>,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct Event {
    pub time_us: u64,
    pub lane: u8,
    pub state: State,
    pub order: u32,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum State {
    Press,
    Release,
}
#[derive(Debug, Clone, Eq, PartialEq)]
pub enum CodecError {
    Truncated,
    BadMagic,
    UnsupportedVersion(u8),
    Invalid(&'static str),
    Limit(&'static str),
}
impl fmt::Display for CodecError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{self:?}")
    }
}
impl std::error::Error for CodecError {}

impl Replay {
    pub fn validate(&self) -> Result<(), CodecError> {
        if !(1..=18).contains(&self.lanes) {
            return Err(CodecError::Invalid("lane count must be 1..=18"));
        }
        if self.metadata.len() > MAX_METADATA_BYTES {
            return Err(CodecError::Limit("metadata"));
        }
        if self.events.len() > MAX_EVENTS {
            return Err(CodecError::Limit("events"));
        }
        for (i, event) in self.events.iter().enumerate() {
            if event.lane >= self.lanes || event.lane > MAX_LANE {
                return Err(CodecError::Invalid("lane out of bounds"));
            }
            if i > 0 {
                let prev = self.events[i - 1];
                if (event.time_us, event.order) < (prev.time_us, prev.order) {
                    return Err(CodecError::Invalid(
                        "events are not ordered by time and stable order",
                    ));
                }
            }
        }
        Ok(())
    }
    pub fn encode(&self) -> Result<Vec<u8>, CodecError> {
        self.validate()?;
        let mut out = Vec::with_capacity(20 + self.metadata.len() + self.events.len() * 8);
        out.extend_from_slice(MAGIC);
        out.push(VERSION);
        out.push(self.lanes);
        put_varint(self.metadata.len() as u64, &mut out);
        out.extend_from_slice(&self.metadata);
        put_varint(self.events.len() as u64, &mut out);
        let mut previous = 0;
        for event in &self.events {
            put_varint(event.time_us - previous, &mut out);
            previous = event.time_us;
            out.push(event.lane);
            out.push(u8::from(event.state == State::Release));
            put_varint(u64::from(event.order), &mut out);
        }
        Ok(out)
    }
    pub fn decode(bytes: &[u8]) -> Result<Self, CodecError> {
        let mut r = Reader { bytes, pos: 0 };
        if r.take(4)? != MAGIC {
            return Err(CodecError::BadMagic);
        }
        let version = r.byte()?;
        if version != VERSION {
            return Err(CodecError::UnsupportedVersion(version));
        }
        let lanes = r.byte()?;
        let metadata_len =
            usize::try_from(r.varint()?).map_err(|_| CodecError::Limit("metadata"))?;
        if metadata_len > MAX_METADATA_BYTES {
            return Err(CodecError::Limit("metadata"));
        }
        let metadata = r.take(metadata_len)?.to_vec();
        let count = usize::try_from(r.varint()?).map_err(|_| CodecError::Limit("events"))?;
        if count > MAX_EVENTS {
            return Err(CodecError::Limit("events"));
        }
        let mut events = Vec::with_capacity(count);
        let mut time = 0u64;
        for _ in 0..count {
            time = time
                .checked_add(r.varint()?)
                .ok_or(CodecError::Invalid("timestamp overflow"))?;
            let lane = r.byte()?;
            let state = match r.byte()? {
                0 => State::Press,
                1 => State::Release,
                _ => return Err(CodecError::Invalid("invalid state")),
            };
            let order =
                u32::try_from(r.varint()?).map_err(|_| CodecError::Invalid("order overflow"))?;
            events.push(Event {
                time_us: time,
                lane,
                state,
                order,
            });
        }
        if r.pos != bytes.len() {
            return Err(CodecError::Invalid("trailing bytes"));
        }
        let replay = Self {
            lanes,
            metadata,
            events,
        };
        replay.validate()?;
        Ok(replay)
    }
}
fn put_varint(mut n: u64, out: &mut Vec<u8>) {
    while n >= 128 {
        out.push((n as u8) | 0x80);
        n >>= 7;
    }
    out.push(n as u8);
}
struct Reader<'a> {
    bytes: &'a [u8],
    pos: usize,
}
impl Reader<'_> {
    fn take(&mut self, n: usize) -> Result<&[u8], CodecError> {
        let end = self.pos.checked_add(n).ok_or(CodecError::Truncated)?;
        let out = self.bytes.get(self.pos..end).ok_or(CodecError::Truncated)?;
        self.pos = end;
        Ok(out)
    }
    fn byte(&mut self) -> Result<u8, CodecError> {
        Ok(self.take(1)?[0])
    }
    fn varint(&mut self) -> Result<u64, CodecError> {
        let mut value = 0u64;
        for shift in (0..=63).step_by(7) {
            let byte = self.byte()?;
            if shift == 63 && byte > 1 {
                return Err(CodecError::Invalid("varint overflow"));
            }
            value |= u64::from(byte & 0x7f) << shift;
            if byte & 0x80 == 0 {
                return Ok(value);
            }
        }
        Err(CodecError::Invalid("varint overflow"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn sample() -> Replay {
        Replay {
            lanes: 4,
            metadata: b"fixture".to_vec(),
            events: vec![
                Event {
                    time_us: 1_000_000,
                    lane: 2,
                    state: State::Press,
                    order: 0,
                },
                Event {
                    time_us: 1_000_000,
                    lane: 2,
                    state: State::Release,
                    order: 1,
                },
                Event {
                    time_us: 1_000_256,
                    lane: 0,
                    state: State::Press,
                    order: 0,
                },
            ],
        }
    }
    #[test]
    fn deterministic_round_trip_and_truncation() {
        let replay = sample();
        let a = replay.encode().unwrap();
        assert_eq!(a, replay.encode().unwrap());
        assert_eq!(Replay::decode(&a).unwrap(), replay);
        for end in 0..a.len() {
            assert!(Replay::decode(&a[..end]).is_err());
        }
    }
    #[test]
    fn rejects_bad_order_lane_and_limits() {
        let mut replay = sample();
        replay.events.swap(0, 2);
        assert!(replay.encode().is_err());
        replay = sample();
        replay.events[0].lane = 4;
        assert!(replay.encode().is_err());
        replay = sample();
        replay.metadata = vec![0; MAX_METADATA_BYTES + 1];
        assert!(replay.encode().is_err());
    }
}
