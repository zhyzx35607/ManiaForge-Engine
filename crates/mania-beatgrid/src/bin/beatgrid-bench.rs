fn main() {
    if let Err(error) = mania_beatgrid::cli::run(Some("bench")) {
        eprintln!("beatgrid-bench: {error}");
        std::process::exit(2);
    }
}
