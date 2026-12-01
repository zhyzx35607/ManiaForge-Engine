use mania_audio::{
    analyze, AnalysisConfig, ChannelLayout, Downmix, StreamingAnalyzer, MAX_INPUT_FRAMES,
};
use std::{
    env,
    error::Error,
    fs,
    io::{self, Read, Seek},
};

fn main() {
    if let Err(error) = run() {
        eprintln!("mania-audio: {error}");
        std::process::exit(2);
    }
}

fn run() -> Result<(), Box<dyn Error>> {
    let args: Vec<String> = env::args().collect();
    if args.len() < 2 {
        return Err("usage: mania-audio synthetic [--bpm N] [--sample-rate HZ] [--seconds N] [--seed N] | pcm-json FILE.json | wav FILE.wav [--downmix average|left|right]".into());
    }
    let (pcm, sample_rate) = match args[1].as_str() {
        "synthetic" => {
            let bpm = option(&args[2..], "--bpm")
                .unwrap_or("120")
                .parse::<f64>()?;
            let rate = option(&args[2..], "--sample-rate")
                .unwrap_or("44100")
                .parse::<u32>()?;
            let seconds = option(&args[2..], "--seconds")
                .unwrap_or("12")
                .parse::<u32>()?;
            let seed = option(&args[2..], "--seed").unwrap_or("7").parse::<u32>()?;
            if !bpm.is_finite() || bpm < 30.0 || bpm > 300.0 || rate == 0 || seconds == 0 {
                return Err(
                    "BPM must be in 30..=300 and sample rate and duration must be positive".into(),
                );
            }
            (click_track(bpm, rate, seconds, seed)?, rate)
        }
        "pcm-json" => {
            let path = args.get(2).ok_or("pcm-json requires a JSON file")?;
            let input: PcmFixture = serde_json::from_slice(&fs::read(path)?)?;
            if input.sample_rate == 0 {
                return Err("sample rate must be greater than zero".into());
            }
            if input.samples.len() > MAX_INPUT_FRAMES {
                return Err("PCM input exceeds frame limit".into());
            }
            (input.samples, input.sample_rate)
        }
        "wav" => {
            let path = args.get(2).ok_or("wav requires a file")?;
            let downmix = match option(&args[3..], "--downmix").unwrap_or("average") {
                "average" => Downmix::Average,
                "left" => Downmix::Left,
                "right" => Downmix::Right,
                _ => return Err("downmix must be average, left, or right".into()),
            };
            let result = analyze_wav(path, downmix)?;
            println!("{}", serde_json::to_string(&result)?);
            return Ok(());
        }
        _ => return Err("expected synthetic or pcm-json command".into()),
    };
    if pcm.is_empty() || pcm.len() > MAX_INPUT_FRAMES {
        return Err("PCM must contain between 1 and MAX_INPUT_FRAMES samples".into());
    }
    if !(8_000..=192_000).contains(&sample_rate) {
        return Err("sample rate must be in 8000..=192000 Hz".into());
    }
    let result = analyze(&pcm, sample_rate, &AnalysisConfig::default())?;
    println!("{}", serde_json::to_string(&result)?);
    Ok(())
}

fn analyze_wav(path: &str, downmix: Downmix) -> Result<mania_audio::Analysis, Box<dyn Error>> {
    let mut file = fs::File::open(path)?;
    let mut header = [0u8; 12];
    file.read_exact(&mut header)?;
    if &header[..4] != b"RIFF" || &header[8..] != b"WAVE" {
        return Err("expected RIFF/WAVE input".into());
    }
    let mut format = None;
    let mut data = None;
    loop {
        let mut chunk = [0u8; 8];
        match file.read_exact(&mut chunk) {
            Ok(()) => {}
            Err(error) if error.kind() == io::ErrorKind::UnexpectedEof => break,
            Err(error) => return Err(error.into()),
        }
        let size = u32::from_le_bytes(chunk[4..8].try_into()?) as usize;
        match &chunk[..4] {
            b"fmt " => {
                if !(16..=4096).contains(&size) {
                    return Err("invalid WAV format chunk".into());
                }
                let mut bytes = vec![0; size];
                file.read_exact(&mut bytes)?;
                format = Some((
                    u16::from_le_bytes([bytes[0], bytes[1]]),
                    u16::from_le_bytes([bytes[2], bytes[3]]),
                    u32::from_le_bytes(bytes[4..8].try_into()?),
                    u16::from_le_bytes(bytes[14..16].try_into()?),
                    u16::from_le_bytes(bytes[0..2].try_into()?),
                ));
                if !size.is_multiple_of(2) {
                    file.read_exact(&mut [0])?;
                }
            }
            b"data" => {
                data = Some((size, file.stream_position()?));
                file.seek(std::io::SeekFrom::Current(
                    size as i64 + (!size.is_multiple_of(2)) as i64,
                ))?;
            }
            _ => {
                file.seek(std::io::SeekFrom::Current(
                    size as i64 + (!size.is_multiple_of(2)) as i64,
                ))?;
            }
        }
    }
    let (encoding, channel_count, sample_rate, bits, _) =
        format.ok_or("WAV format chunk is missing")?;
    let channels = usize::from(channel_count);
    let layout = match channels {
        1 => ChannelLayout::Mono,
        2 => ChannelLayout::Stereo,
        _ => return Err("WAV supports mono or stereo audio".into()),
    };
    if !(8_000..=192_000).contains(&sample_rate) {
        return Err("WAV sample rate must be in 8000..=192000 Hz".into());
    }
    let (data_size, data_offset) = data.ok_or("WAV data chunk is missing")?;
    let width = usize::from(bits).div_ceil(8);
    if !matches!((encoding, bits), (1, 8 | 16 | 24 | 32) | (3, 32 | 64)) {
        return Err("WAV must use PCM 8/16/24/32-bit or IEEE float 32/64-bit samples".into());
    }
    let stride = width
        .checked_mul(channels)
        .ok_or("WAV frame width overflow")?;
    if data_size % stride != 0 || data_size / stride > mania_audio::MAX_INPUT_FRAMES {
        return Err("WAV is partial or exceeds PCM frame limit".into());
    }
    if data_size == 0 {
        return Err("WAV must contain complete nonempty PCM frames".into());
    }
    let _layout = layout;
    file.seek(std::io::SeekFrom::Start(data_offset))?;
    let mut analyzer = StreamingAnalyzer::new(sample_rate, AnalysisConfig::default())?;
    let mut remaining = data_size;
    let frame_bytes = width * channels;
    let mut raw = vec![0u8; frame_bytes * 4096];
    let mut mono = Vec::with_capacity(4096);
    while remaining > 0 {
        let amount = remaining.min(raw.len());
        file.read_exact(&mut raw[..amount])?;
        for frame in raw[..amount].chunks_exact(frame_bytes) {
            let left = decode_sample(&frame[..width], encoding, bits)?;
            let value = if channels == 1 {
                left
            } else {
                let right = decode_sample(&frame[width..], encoding, bits)?;
                match downmix {
                    Downmix::Average => (left + right) * 0.5,
                    Downmix::Left => left,
                    Downmix::Right => right,
                }
            };
            mono.push(value);
            if mono.len() == mono.capacity() {
                analyzer.push(&mono);
                mono.clear();
            }
        }
        remaining -= amount;
    }
    analyzer.push(&mono);
    if analyzer.exceeded_limit() {
        return Err("WAV exceeds PCM frame limit".into());
    }
    Ok(analyzer.finish())
}

fn decode_sample(raw: &[u8], encoding: u16, bits: u16) -> Result<f32, Box<dyn Error>> {
    let value = if encoding == 3 {
        if bits == 32 {
            f32::from_le_bytes(raw.try_into()?)
        } else {
            f64::from_le_bytes(raw.try_into()?) as f32
        }
    } else {
        match bits {
            8 => (i32::from(raw[0]) - 128) as f32 / 128.0,
            16 => i16::from_le_bytes(raw.try_into()?) as f32 / 32768.0,
            24 => {
                let value =
                    i32::from(raw[0]) | (i32::from(raw[1]) << 8) | (i32::from(raw[2]) << 16);
                ((value << 8) >> 8) as f32 / 8_388_608.0
            }
            32 => i32::from_le_bytes(raw.try_into()?) as f32 / 2_147_483_648.0,
            _ => return Err("unsupported sample width".into()),
        }
    };
    Ok(value)
}

#[derive(serde::Deserialize)]
struct PcmFixture {
    sample_rate: u32,
    samples: Vec<f32>,
}

fn option<'a>(args: &'a [String], name: &str) -> Option<&'a str> {
    args.iter()
        .position(|arg| arg == name)
        .and_then(|index| args.get(index + 1))
        .map(String::as_str)
}

fn click_track(
    bpm: f64,
    sample_rate: u32,
    seconds: u32,
    mut state: u32,
) -> Result<Vec<f32>, Box<dyn Error>> {
    let frames = (sample_rate as usize)
        .checked_mul(seconds as usize)
        .ok_or("fixture size overflow")?;
    if frames > mania_audio::MAX_INPUT_FRAMES {
        return Err("fixture exceeds PCM frame limit".into());
    }
    let mut samples = vec![0.0; frames];
    let interval = 60.0 / bpm * sample_rate as f64;
    let mut beat = 0.0;
    while beat < frames as f64 {
        let start = beat.round() as usize;
        for (index, sample) in samples
            .iter_mut()
            .enumerate()
            .skip(start)
            .take(120.min(frames - start))
        {
            *sample += (-((index - start) as f32) / 18.0).exp() * 0.8;
        }
        beat += interval;
    }
    for sample in &mut samples {
        state = state.wrapping_mul(1664525).wrapping_add(1013904223);
        *sample += ((state >> 8) as f32 / 16_777_216.0 - 0.5) * 0.001;
    }
    Ok(samples)
}
