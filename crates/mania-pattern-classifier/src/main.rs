use mania_parser::{parse, Chart};
use mania_pattern_classifier::{classify, compare_fingerprints, temporal, Config};
use std::{
    env, fs,
    io::{self, Read},
};

fn read_chart(path: &str) -> Result<Chart, Box<dyn std::error::Error>> {
    let mut input = String::new();
    if path == "-" {
        io::stdin().read_to_string(&mut input)?;
    } else {
        input = fs::read_to_string(path)?;
    }
    Ok(if path.ends_with(".json") || path == "-" {
        serde_json::from_str(&input)?
    } else {
        parse(&input)?
    })
}
fn run() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("generate") if args.len() == 3 => {
            let profile = args[1].as_str();
            let count: usize = args[2].parse()?;
            let chart = mania_pattern_classifier::fixtures::generate(profile, count)?;
            println!("{}", serde_json::to_string(&chart)?);
        }
        Some("analyze") if args.len() == 2 => {
            #[derive(serde::Deserialize)]
            struct InputDocument {
                schema_version: u8,
                chart: temporal::Chart,
            }
            let input = fs::read_to_string(&args[1])?;
            let document: InputDocument = serde_json::from_str(&input)?;
            if document.schema_version != 1 {
                return Err("unsupported input schema_version".into());
            }
            let report = temporal::classify(
                &document.chart,
                &temporal::ClassifierConfig::default(),
            )?;
            println!("{}", serde_json::to_string_pretty(&report)?);
        }
        Some("windowed") if args.len() >= 2 => {
            let chart = read_chart(&args[1])?;
            let mut config = mania_pattern_classifier::windowed::Config::default();
            let mut time_range_keyed = false;
            let mut i = 2;
            while i < args.len() {
                if args[i] == "--time-range-keyed" {
                    time_range_keyed = true;
                    i += 1;
                    continue;
                }
                let value = args.get(i + 1).ok_or("option requires a value")?;
                match args[i].as_str() {
                    "--window-ms" => config.window_ms = value.parse()?,
                    "--overlap-percent" => config.overlap_percent = value.parse()?,
                    "--minimum-stream-nps" => config.minimum_stream_nps = value.parse()?,
                    "--minimum-jack-ratio" => config.minimum_jack_ratio = value.parse()?,
                    "--minimum-chord-ratio" => config.minimum_chord_ratio = value.parse()?,
                    "--minimum-confidence" => config.minimum_confidence = value.parse()?,
                    "--minimum-hold-interactions" => {
                        config.minimum_hold_interactions = value.parse()?
                    }
                    "--minimum-jump-size" => config.minimum_jump_size = value.parse()?,
                    "--minimum-handstream-alternation-ratio" => {
                        config.minimum_handstream_alternation_ratio = value.parse()?
                    }
                    "--minimum-chordstream-ratio" => {
                        config.minimum_chordstream_ratio = value.parse()?
                    }
                    "--minimum-crossover-transitions" => {
                        config.minimum_crossover_transitions = value.parse()?
                    }
                    "--minimum-hand-lock-ratio" => config.minimum_hand_lock_ratio = value.parse()?,
                    "--minimum-roll-transitions" => config.minimum_roll_transitions = value.parse()?,
                    "--minimum-lane-transitions" => config.minimum_lane_transitions = value.parse()?,
                    _ => return Err(format!("unknown option {}", args[i]).into()),
                }
                i += 2;
            }
            let malformed_event = chart
                .hit_objects
                .iter()
                .enumerate()
                .find(|(_, object)| {
                    object.column >= chart.keys
                        || object.time < 0
                        || object.time > mania_pattern_classifier::MAX_CHART_DURATION_MS
                        || object.end_time < object.time
                        || object.end_time > mania_pattern_classifier::MAX_CHART_DURATION_MS
                        || (!object.is_hold && object.end_time != object.time)
                })
                .map(|(index, _)| index)
                .or_else(|| {
                    chart
                        .hit_objects
                        .windows(2)
                        .position(|pair| pair[0].time > pair[1].time)
                        .map(|index| index + 1)
                });
            if let Some(index) = malformed_event {
                let report = serde_json::json!({
                    "report_schema": "mania-pattern-classification",
                    "schema_version": mania_pattern_classifier::windowed::SCHEMA_VERSION,
                    "feature_version": mania_pattern_classifier::windowed::FEATURE_VERSION,
                    "windows": [], "segments": [], "summary": {},
                    "diagnostics": [{
                        "code": "malformed_chart",
                        "message": "hit object has an invalid lane or time range",
                        "event_range": [index, index + 1]
                    }]
                });
                println!("{}", serde_json::to_string(&report)?);
                return Err("chart contains malformed hit objects".into());
            }
            let report = mania_pattern_classifier::windowed::classify(&chart, &config)?;
            if time_range_keyed {
                let keyed: std::collections::BTreeMap<String, _> = report.segments.iter().map(|segment| {
                    (format!("{}-{}", segment.start_time, segment.end_time), segment)
                }).collect();
                println!("{}", serde_json::to_string(&keyed)?);
            } else {
                println!("{}", serde_json::to_string(&report)?);
            }
        }
        Some("compare") if args.len()==3 => {
            let equal=compare_fingerprints(&args[1],&args[2]);
            println!("{{\"equal\":{equal}}}");
        }
        Some("classify") if args.len()>=2 => {
            let chart=read_chart(&args[1])?;
            let mut config=Config::default();
            let mut i=2;
            while i<args.len() {
                let value=args.get(i+1).ok_or("option requires a value")?;
                match args[i].as_str() {
                    "--max-region-ms"=>config.max_region_ms=value.parse()?,
                    "--max-events"=>config.max_region_events=value.parse()?,
                    "--max-transition-ms"=>config.max_transition_ms=value.parse()?,
                    "--timing-tolerance-ms"=>config.timing_tolerance_ms=value.parse()?,
                    "--lane-map"=>config.lane_mapping=value.split(',').map(str::parse).collect::<Result<_,_>>()?,
                    _=>return Err(format!("unknown option {}",args[i]).into()),
                }
                i+=2;
            }
            let mut report = classify(&chart,&config)?;
            for section in &mut report.sections {
                for evidence in &mut section.features.feature_evidence {
                    evidence.feature = format!("event_range[{}..{}].{}", section.event_range[0], section.event_range[1], evidence.feature);
                }
            }
            println!("{}",serde_json::to_string(&report)?);
        }
        _=>return Err("usage: mania-pattern-classifier generate sparse|dense|adversarial COUNT | analyze INPUT.json | windowed CHART.json|- [--window-ms N --overlap-percent N --minimum-stream-nps R --minimum-jack-ratio R --minimum-chord-ratio R --minimum-confidence R --minimum-hold-interactions N --minimum-jump-size N --minimum-hand-lock-ratio R --minimum-roll-transitions N --minimum-lane-transitions N --minimum-handstream-alternation-ratio R --minimum-chordstream-ratio R --minimum-crossover-transitions N] | classify FILE.osu|CHART.json|- [--max-region-ms N --max-events N --max-transition-ms N --timing-tolerance-ms N --lane-map L0,L1,...] | compare FINGERPRINT FINGERPRINT".into()),
    }
    Ok(())
}
fn main() {
    if let Err(e) = run() {
        eprintln!("mania-pattern-classifier: {e}");
        std::process::exit(2);
    }
}
