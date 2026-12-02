use mania_replay_codec::{Event, Replay, State};
use std::{env, fs, process::ExitCode};
fn run() -> Result<String, Box<dyn std::error::Error>> {
    let args: Vec<String> = env::args().collect();
    match args.get(1).map(String::as_str) {
        Some("encode") if args.len() == 4 => { let replay: Replay = serde_json::from_slice(&fs::read(&args[2])?)?; fs::write(&args[3], replay.encode()?)?; Ok(format!("encoded {} events", replay.events.len())) }
        Some("decode") | Some("inspect") if args.len() == 3 => { let bytes=fs::read(&args[2])?; let replay=Replay::decode(&bytes)?; if args[1]=="inspect" { Ok(format!("version=1 lanes={} events={} metadata_bytes={} encoded_bytes={}",replay.lanes,replay.events.len(),replay.metadata.len(),bytes.len())) } else { Ok(serde_json::to_string_pretty(&replay)?) } }
        Some("roundtrip") if args.len() == 3 => { let replay=fixture(args[2].parse()?); let bytes=replay.encode()?; let decoded=Replay::decode(&bytes)?; if decoded != replay { return Err("round-trip mismatch".into()); } Ok(format!("events={} encoded_bytes={} json_bytes={}",replay.events.len(),bytes.len(),serde_json::to_vec(&replay)?.len())) }
        _ => Err("usage: mania-replay-codec encode INPUT.json OUTPUT.mfrc | decode|inspect INPUT.mfrc | roundtrip EVENT_COUNT".into()),
    }
}
fn fixture(count: usize) -> Replay {
    let mut events = Vec::with_capacity(count);
    for i in 0..count {
        let time = (i as u64) * 125_000;
        let lane = (i % 4) as u8;
        events.push(Event {
            time_us: time,
            lane,
            state: State::Press,
            order: 0,
        });
        events.push(Event {
            time_us: time + 60_000,
            lane,
            state: State::Release,
            order: 1,
        });
    }
    Replay {
        lanes: 4,
        metadata: b"synthetic-fixture-v1".to_vec(),
        events,
    }
}
fn main() -> ExitCode {
    match run() {
        Ok(output) => {
            println!("{output}");
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("mania-replay-codec: {error}");
            ExitCode::FAILURE
        }
    }
}
