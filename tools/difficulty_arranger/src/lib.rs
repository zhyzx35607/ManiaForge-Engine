use mania_chart_converter::{import, CanonicalChart, Format, HitObject};
use std::{
    collections::{BTreeMap, BTreeSet, VecDeque},
    error::Error,
    fs,
    path::{Path, PathBuf},
};

type Result<T> = std::result::Result<T, Box<dyn Error>>;

#[derive(Clone, Copy)]
struct Preset {
    name: &'static str,
    target_density: f64,
}

impl Preset {
    fn parse(value: &str) -> Result<Self> {
        match value {
            "gentle" => Ok(Self {
                name: "Gentle",
                target_density: 0.70,
            }),
            "easy" => Ok(Self {
                name: "Easy",
                target_density: 0.50,
            }),
            _ => Err("preset must be gentle or easy".into()),
        }
    }
}

#[derive(Clone, Debug)]
struct PhraseDensity {
    before: usize,
    after: usize,
}

struct Arrangement {
    output: String,
    source_notes: usize,
    retained_notes: usize,
    source_holds: usize,
    retained_holds: usize,
    phrases: Vec<PhraseDensity>,
}

#[derive(Clone, Copy)]
struct TempoSegment {
    time_ms: f64,
    beat_length_ms: f64,
    beat_at_start: f64,
}

struct EventGroup {
    phrase: i64,
    object_indices: Vec<usize>,
}

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
struct ObjectKey {
    time: i64,
    column: u8,
    end_time: i64,
    is_hold: bool,
}

pub fn run(args: &[String]) -> Result<()> {
    if args.len() == 1 && (args[0] == "--help" || args[0] == "-h") {
        println!("usage: difficulty-arranger FILE.osu --preset gentle|easy --output FILE.osu");
        println!("       maniaforge arrange FILE.osu --preset gentle|easy --output FILE.osu");
        return Ok(());
    }
    let input_path = args
        .first()
        .ok_or("usage: difficulty-arranger FILE.osu --preset gentle|easy --output FILE.osu")?;
    let preset_value = option(args, "--preset").ok_or("--preset is required")?;
    let output_path = option(args, "--output").ok_or("--output is required")?;
    let preset = Preset::parse(preset_value)?;
    if same_file_path(input_path, output_path)? {
        return Err("output must be a separate file so the source chart stays untouched".into());
    }

    let source = fs::read_to_string(input_path)?;
    let arrangement = arrange_source(&source, preset)?;
    fs::write(output_path, &arrangement.output)?;

    let actual_density = if arrangement.source_notes == 0 {
        0.0
    } else {
        arrangement.retained_notes as f64 / arrangement.source_notes as f64
    };
    println!(
        "{} difficulty · {} → {} notes · target {:.0}% · actual {:.1}% · holds {} → {}",
        preset.name,
        arrangement.source_notes,
        arrangement.retained_notes,
        preset.target_density * 100.0,
        actual_density * 100.0,
        arrangement.source_holds,
        arrangement.retained_holds,
    );
    print_density(&arrangement.phrases, preset.name);
    println!("Wrote {}", output_path);
    Ok(())
}

fn arrange_source(source: &str, preset: Preset) -> Result<Arrangement> {
    let imported = import(source, Format::Osu)?;
    let mut chart = imported.chart;
    if chart.keys != 4 {
        return Err(format!("expected a four-key chart, found {}K", chart.keys).into());
    }
    if chart.hit_objects.is_empty() {
        return Err("source chart has no hit objects to arrange".into());
    }
    if imported.diagnostics.iter().any(|diagnostic| {
        diagnostic.severity == mania_chart_converter::Severity::Error
            || diagnostic.field.starts_with("hit_object")
            || diagnostic.field == "record"
    }) {
        return Err(
            "source contains a hit object or timing record the importer cannot retain".into(),
        );
    }
    if count_records(source, "HitObjects") != chart.hit_objects.len()
        || count_records(source, "TimingPoints") != chart.timing_points.len()
    {
        return Err("source has a malformed or unsupported hit object or timing record".into());
    }

    let segments = tempo_segments(&chart)?;
    let groups = event_groups(&chart, &segments);
    let mut retained_groups = vec![false; groups.len()];
    let mut first_group_in_phrase = BTreeSet::new();
    for (index, group) in groups.iter().enumerate() {
        if first_group_in_phrase.insert(group.phrase) {
            retained_groups[index] = true;
        }
    }

    let source_notes = chart.hit_objects.len();
    let source_holds = chart
        .hit_objects
        .iter()
        .filter(|object| object.is_hold)
        .count();
    let target_notes = (source_notes as f64 * preset.target_density).ceil() as usize;
    let anchor_notes = groups
        .iter()
        .zip(&retained_groups)
        .filter(|(_, retained)| **retained)
        .map(|(group, _)| group.object_indices.len())
        .sum::<usize>();
    let candidate_note_count = groups
        .iter()
        .zip(&retained_groups)
        .filter(|(_, retained)| !**retained)
        .map(|(group, _)| group.object_indices.len())
        .sum::<usize>();
    let additional_notes = target_notes
        .saturating_sub(anchor_notes)
        .min(candidate_note_count);
    retain_evenly_spaced_groups(&mut retained_groups, additional_notes, candidate_note_count);

    let mut keep_object = vec![false; source_notes];
    for (group, retained) in groups.iter().zip(&retained_groups) {
        if *retained {
            for &object_index in &group.object_indices {
                keep_object[object_index] = true;
            }
        }
    }
    let source_object_lines = source_object_lines(source, &chart)?;
    let retained_object_lines = source_object_lines
        .into_iter()
        .zip(&keep_object)
        .filter_map(|(line, keep)| keep.then_some(line))
        .collect::<Vec<_>>();
    let retained_objects = chart
        .hit_objects
        .iter()
        .zip(&keep_object)
        .filter_map(|(object, keep)| keep.then_some(object.clone()))
        .collect::<Vec<_>>();
    chart.hit_objects = retained_objects;
    chart.metadata.version = difficulty_name(&chart.metadata.version, preset.name);
    let rewritten = rewrite_source(source, &chart.metadata.version, &retained_object_lines)?;
    let phrases = phrase_densities(&groups, &retained_groups);
    let retained_notes = chart.hit_objects.len();
    let retained_holds = chart
        .hit_objects
        .iter()
        .filter(|object| object.is_hold)
        .count();

    Ok(Arrangement {
        output: rewritten,
        source_notes,
        retained_notes,
        source_holds,
        retained_holds,
        phrases,
    })
}

fn tempo_segments(chart: &CanonicalChart) -> Result<Vec<TempoSegment>> {
    let mut tempo_points = chart
        .timing_points
        .iter()
        .filter(|point| point.uninherited && point.beat_length > 0.0)
        .copied()
        .collect::<Vec<_>>();
    tempo_points.sort_by(|left, right| left.time.total_cmp(&right.time));
    if tempo_points.is_empty() {
        return Err(
            "a positive uninherited timing point is required to find musical phrases".into(),
        );
    }

    let mut unique_points = Vec::with_capacity(tempo_points.len());
    for point in tempo_points {
        if let Some(previous) = unique_points.last() {
            let previous: &mania_chart_converter::TimingPoint = previous;
            if previous.time == point.time {
                if previous.beat_length.to_bits() != point.beat_length.to_bits() {
                    return Err(format!("conflicting tempo points at {} ms", point.time).into());
                }
                continue;
            }
        }
        unique_points.push(point);
    }

    let mut segments = Vec::with_capacity(unique_points.len());
    let mut beat_at_start = 0.0;
    for (index, point) in unique_points.iter().enumerate() {
        if index > 0 {
            let previous = unique_points[index - 1];
            beat_at_start += (point.time - previous.time) / previous.beat_length;
        }
        segments.push(TempoSegment {
            time_ms: point.time,
            beat_length_ms: point.beat_length,
            beat_at_start,
        });
    }
    Ok(segments)
}

fn event_groups(chart: &CanonicalChart, segments: &[TempoSegment]) -> Vec<EventGroup> {
    let mut groups = Vec::new();
    let mut index = 0;
    while index < chart.hit_objects.len() {
        let time = chart.hit_objects[index].time;
        let mut end = index + 1;
        while end < chart.hit_objects.len() && chart.hit_objects[end].time == time {
            end += 1;
        }
        let beat = beat_position(time as f64, segments);
        groups.push(EventGroup {
            phrase: (beat / 16.0).floor() as i64,
            object_indices: (index..end).collect(),
        });
        index = end;
    }
    groups
}

fn source_object_lines(source: &str, chart: &CanonicalChart) -> Result<Vec<String>> {
    let mut lines_by_object = BTreeMap::<ObjectKey, VecDeque<String>>::new();
    let mut section = "";
    for raw_line in source.lines() {
        let trimmed = raw_line.trim();
        if trimmed.starts_with('[') && trimmed.ends_with(']') {
            section = &trimmed[1..trimmed.len() - 1];
        } else if section == "HitObjects" && !trimmed.is_empty() && !trimmed.starts_with("//") {
            let fields = raw_line.split(',').map(str::trim).collect::<Vec<_>>();
            let x = fields
                .first()
                .and_then(|field| field.parse::<f64>().ok())
                .ok_or("could not map a parsed note back to its source row")?;
            let time = fields
                .get(2)
                .and_then(|field| field.parse::<i64>().ok())
                .ok_or("could not map a parsed note back to its source row")?;
            let kind = fields
                .get(3)
                .and_then(|field| field.parse::<u16>().ok())
                .ok_or("could not map a parsed note back to its source row")?;
            let is_hold = kind & 128 != 0;
            let end_time = if is_hold {
                fields
                    .get(5)
                    .and_then(|field| field.split(':').next())
                    .and_then(|field| field.parse::<i64>().ok())
                    .ok_or("could not map a parsed hold back to its source row")?
            } else {
                time
            };
            let column = ((x * f64::from(chart.keys) / 512.0).floor() as u8)
                .min(chart.keys.saturating_sub(1));
            lines_by_object
                .entry(ObjectKey {
                    time,
                    column,
                    end_time,
                    is_hold,
                })
                .or_default()
                .push_back(raw_line.to_owned());
        }
    }

    let mut lines = Vec::with_capacity(chart.hit_objects.len());
    for object in &chart.hit_objects {
        let key = ObjectKey::from(object);
        let line = lines_by_object
            .get_mut(&key)
            .and_then(VecDeque::pop_front)
            .ok_or("could not match every parsed note to its source row")?;
        lines.push(line);
    }
    if lines_by_object.values().any(|rows| !rows.is_empty()) {
        return Err("source contains a note row outside the supported chart subset".into());
    }
    Ok(lines)
}

impl From<&HitObject> for ObjectKey {
    fn from(object: &HitObject) -> Self {
        Self {
            time: object.time,
            column: object.column,
            end_time: object.end_time,
            is_hold: object.is_hold,
        }
    }
}

fn beat_position(time_ms: f64, segments: &[TempoSegment]) -> f64 {
    let first = segments[0];
    let segment = segments
        .iter()
        .rev()
        .find(|segment| time_ms >= segment.time_ms)
        .copied()
        .unwrap_or(first);
    segment.beat_at_start + (time_ms - segment.time_ms) / segment.beat_length_ms
}

fn retain_evenly_spaced_groups(retained: &mut [bool], target_notes: usize, candidate_notes: usize) {
    if target_notes == 0 || candidate_notes == 0 {
        return;
    }
    let candidate_group_count = retained.iter().filter(|keep| !**keep).count();
    let target_group_count = (((target_notes as u128 * candidate_group_count as u128)
        + (candidate_notes / 2) as u128)
        / candidate_notes as u128) as usize;
    let target_group_count = target_group_count.min(candidate_group_count);
    if target_group_count == 0 {
        return;
    }

    let mut candidate_index = 0usize;
    let mut target_index = 0usize;
    for keep in retained.iter_mut() {
        if *keep {
            continue;
        }
        let target_position = (((2 * target_index + 1) as u128 * candidate_group_count as u128)
            / (2 * target_group_count) as u128) as usize;
        if candidate_index == target_position {
            *keep = true;
            target_index += 1;
        }
        candidate_index += 1;
    }
}

fn phrase_densities(groups: &[EventGroup], retained: &[bool]) -> Vec<PhraseDensity> {
    let mut phrases = BTreeMap::<i64, PhraseDensity>::new();
    for (group, keep) in groups.iter().zip(retained) {
        let phrase = phrases.entry(group.phrase).or_insert(PhraseDensity {
            before: 0,
            after: 0,
        });
        phrase.before += group.object_indices.len();
        if *keep {
            phrase.after += group.object_indices.len();
        }
    }
    phrases.into_values().collect()
}

fn print_density(phrases: &[PhraseDensity], preset_name: &str) {
    let maximum = phrases
        .iter()
        .map(|phrase| phrase.before)
        .max()
        .unwrap_or(1);
    let width = 24usize;
    for (index, phrase) in phrases.iter().enumerate() {
        let before_width = phrase.before * width / maximum;
        let after_width = phrase.after * width / maximum;
        println!(
            "phrase {:02} | original {:<24} {:>3} | {:<7} {:<24} {:>3}",
            index + 1,
            "█".repeat(before_width.max(1)),
            phrase.before,
            preset_name,
            "█".repeat(after_width),
            phrase.after,
        );
    }
}

fn count_records(source: &str, wanted_section: &str) -> usize {
    let mut section = "";
    let mut count = 0;
    for line in source.lines() {
        let line = line.trim();
        if line.starts_with('[') && line.ends_with(']') {
            section = &line[1..line.len() - 1];
        } else if section == wanted_section && !line.is_empty() && !line.starts_with("//") {
            count += 1;
        }
    }
    count
}

fn rewrite_source(source: &str, version: &str, hit_object_lines: &[String]) -> Result<String> {
    let default_ending = if source.contains("\r\n") {
        "\r\n"
    } else {
        "\n"
    };
    let mut output = String::with_capacity(source.len());
    let mut section = "";
    let mut in_hit_objects = false;
    let mut hit_objects_written = false;
    let has_metadata_section = source.lines().any(|line| line.trim() == "[Metadata]");
    let mut metadata_seen = false;
    let mut version_written = false;

    for raw in source.split_inclusive('\n') {
        let (line, ending) = split_line_ending(raw);
        let trimmed = line.trim();
        if trimmed.starts_with('[') && trimmed.ends_with(']') {
            if in_hit_objects && !hit_objects_written {
                append_hit_objects(&mut output, hit_object_lines, default_ending);
                hit_objects_written = true;
            }
            if section == "Metadata" && !version_written {
                output.push_str("Version:");
                output.push_str(version);
                output.push_str(default_ending);
                version_written = true;
            }
            section = &trimmed[1..trimmed.len() - 1];
            in_hit_objects = section == "HitObjects";
            if section == "Metadata" {
                metadata_seen = true;
            } else if !has_metadata_section && !version_written {
                output.push_str("[Metadata]");
                output.push_str(default_ending);
                output.push_str("Version:");
                output.push_str(version);
                output.push_str(default_ending);
                metadata_seen = true;
                version_written = true;
            }
            output.push_str(line);
            output.push_str(ending);
            continue;
        }

        if in_hit_objects {
            if !hit_objects_written {
                append_hit_objects(&mut output, hit_object_lines, default_ending);
                hit_objects_written = true;
            }
            continue;
        }
        if section == "Metadata" && trimmed.starts_with("Version:") {
            if version_written {
                return Err("source contains more than one Metadata Version field".into());
            }
            output.push_str("Version:");
            output.push_str(version);
            output.push_str(ending);
            version_written = true;
            continue;
        }
        output.push_str(line);
        output.push_str(ending);
    }

    if in_hit_objects && !hit_objects_written {
        append_hit_objects(&mut output, hit_object_lines, default_ending);
    }
    if !version_written {
        if !output.is_empty() && !output.ends_with('\n') {
            output.push_str(default_ending);
        }
        if metadata_seen {
            output.push_str("Version:");
            output.push_str(version);
            output.push_str(default_ending);
        } else {
            output.push_str("[Metadata]");
            output.push_str(default_ending);
            output.push_str("Version:");
            output.push_str(version);
            output.push_str(default_ending);
        }
    }
    Ok(output)
}

fn split_line_ending(raw: &str) -> (&str, &str) {
    if let Some(line) = raw.strip_suffix("\r\n") {
        (line, "\r\n")
    } else if let Some(line) = raw.strip_suffix('\n') {
        (line, "\n")
    } else {
        (raw, "")
    }
}

fn append_hit_objects(output: &mut String, lines: &[String], ending: &str) {
    for line in lines {
        output.push_str(line);
        output.push_str(ending);
    }
}

fn difficulty_name(version: &str, preset_name: &str) -> String {
    let version = version.trim();
    if version.is_empty() {
        preset_name.to_owned()
    } else {
        format!("{version} ({preset_name})")
    }
}

fn option<'a>(args: &'a [String], name: &str) -> Option<&'a str> {
    args.windows(2)
        .find(|pair| pair[0] == name)
        .map(|pair| pair[1].as_str())
}

fn same_file_path(first: &str, second: &str) -> Result<bool> {
    if normalized_path(first)? == normalized_path(second)? {
        return Ok(true);
    }
    let first_metadata = fs::metadata(first)?;
    let second_metadata = match fs::metadata(second) {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(false),
        Err(error) => return Err(error.into()),
    };
    Ok(same_file_identity(&first_metadata, &second_metadata))
}

#[cfg(unix)]
fn same_file_identity(first: &fs::Metadata, second: &fs::Metadata) -> bool {
    use std::os::unix::fs::MetadataExt;
    first.dev() == second.dev() && first.ino() == second.ino()
}

#[cfg(not(unix))]
fn same_file_identity(_first: &fs::Metadata, _second: &fs::Metadata) -> bool {
    false
}

fn normalized_path(value: &str) -> Result<PathBuf> {
    let path = Path::new(value);
    if path.exists() {
        return Ok(fs::canonicalize(path)?);
    }
    let absolute = if path.is_absolute() {
        path.to_owned()
    } else {
        std::env::current_dir()?.join(path)
    };
    let parent = absolute
        .parent()
        .ok_or_else(|| "output path must have a parent directory".to_owned())?;
    let file_name = absolute
        .file_name()
        .ok_or_else(|| "output path must include a file name".to_owned())?;
    Ok(fs::canonicalize(parent)?.join(file_name))
}
