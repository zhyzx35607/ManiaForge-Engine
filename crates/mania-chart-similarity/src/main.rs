use mania_chart_similarity::{
    fingerprint_chart, similarity, Fingerprint, FingerprintConfig, SimilarityReport,
};
use mania_parser::parse;
use serde::Serialize;
use std::{
    env,
    error::Error,
    fs,
    path::{Path, PathBuf},
};

#[derive(Serialize)]
struct RankedCandidate {
    path: PathBuf,
    similarity: SimilarityReport,
}

#[derive(Serialize)]
struct SearchOutput {
    target: PathBuf,
    candidates: Vec<RankedCandidate>,
    skipped_files: usize,
}

fn main() {
    if let Err(error) = run() {
        eprintln!("mania-chart-similarity: {error}");
        std::process::exit(2);
    }
}

fn run() -> Result<(), Box<dyn Error>> {
    let arguments = env::args_os().skip(1).collect::<Vec<_>>();
    match arguments.first().and_then(|value| value.to_str()) {
        Some("fingerprint") if arguments.len() == 2 => {
            let path = PathBuf::from(&arguments[1]);
            let fingerprint = load_fingerprint(&path)?;
            println!("{}", serde_json::to_string_pretty(&fingerprint)?);
            Ok(())
        }
        Some("search") if (3..=5).contains(&arguments.len()) => {
            let target = PathBuf::from(&arguments[1]);
            let corpus = PathBuf::from(&arguments[2]);
            let limit = parse_limit(&arguments[3..])?;
            let target_fingerprint = load_fingerprint(&target)?;
            let output = search(&target, &target_fingerprint, &corpus, limit)?;
            println!("{}", serde_json::to_string_pretty(&output)?);
            Ok(())
        }
        _ => Err("usage: mania-chart-similarity fingerprint FILE.osu | search TARGET.osu CORPUS_DIR [--limit N]".into()),
    }
}

fn parse_limit(arguments: &[std::ffi::OsString]) -> Result<usize, Box<dyn Error>> {
    match arguments {
        [] => Ok(20),
        [flag, value] if flag == "--limit" => {
            let limit = value
                .to_str()
                .ok_or("limit must be a number")?
                .parse::<usize>()?;
            if limit == 0 {
                return Err("limit must be greater than zero".into());
            }
            Ok(limit)
        }
        _ => Err("search accepts only --limit N".into()),
    }
}

fn load_fingerprint(path: &Path) -> Result<Fingerprint, Box<dyn Error>> {
    let source = fs::read_to_string(path)?;
    let chart = parse(&source)?;
    Ok(fingerprint_chart(&chart, &FingerprintConfig::default())?)
}

fn search(
    target_path: &Path,
    target: &Fingerprint,
    corpus: &Path,
    limit: usize,
) -> Result<SearchOutput, Box<dyn Error>> {
    let mut paths = fs::read_dir(corpus)?
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| is_osu_file(path))
        .collect::<Vec<_>>();
    paths.sort();

    let mut candidates = Vec::new();
    let mut skipped_files = 0;
    for path in paths {
        if path == target_path {
            continue;
        }
        match load_fingerprint(&path) {
            Ok(fingerprint) => candidates.push(RankedCandidate {
                path,
                similarity: similarity(target, &fingerprint),
            }),
            Err(_) => skipped_files += 1,
        }
    }
    candidates.sort_by(|a, b| {
        b.similarity
            .score
            .total_cmp(&a.similarity.score)
            .then_with(|| a.path.cmp(&b.path))
    });
    candidates.truncate(limit);
    Ok(SearchOutput {
        target: target_path.to_path_buf(),
        candidates,
        skipped_files,
    })
}

fn is_osu_file(path: &Path) -> bool {
    path.extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| extension.eq_ignore_ascii_case("osu"))
}
