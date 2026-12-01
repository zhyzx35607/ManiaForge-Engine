use mania_timing::{TimingMap, TimingPoint};
use serde::{Deserialize, Serialize};
use std::{env, fs};

#[derive(Deserialize)]
struct Request {
    points: Vec<TimingPoint>,
    #[serde(default)]
    beats: Vec<f64>,
    #[serde(default)]
    times_ms: Vec<f64>,
}

#[derive(Serialize)]
struct Response {
    segments: Vec<mania_timing::Segment>,
    beat_to_time: Vec<Conversion>,
    time_to_beat: Vec<Conversion>,
}
#[derive(Serialize)]
struct Conversion {
    input: f64,
    output: Option<f64>,
}

fn main() {
    if let Err(error) = run() {
        eprintln!("mania-timing: {error}");
        std::process::exit(2);
    }
}

fn run() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<_> = env::args().collect();
    if args.len() != 2 {
        return Err("usage: mania-timing REQUEST.json (use - for stdin)".into());
    }
    let json = if args[1] == "-" {
        use std::io::Read;
        let mut input = String::new();
        std::io::stdin().read_to_string(&mut input)?;
        input
    } else {
        fs::read_to_string(&args[1])?
    };
    let request: Request = serde_json::from_str(&json)?;
    let map = TimingMap::build(&request.points)?;
    let response = Response {
        segments: map.segments().to_vec(),
        beat_to_time: request
            .beats
            .into_iter()
            .map(|input| Conversion {
                output: map.beat_to_time(input),
                input,
            })
            .collect(),
        time_to_beat: request
            .times_ms
            .into_iter()
            .map(|input| Conversion {
                output: map.time_to_beat(input),
                input,
            })
            .collect(),
    };
    println!("{}", serde_json::to_string_pretty(&response)?);
    Ok(())
}
