fn main() {
    if let Err(error) = mania_beatgrid::cli::run(Some("inspect")) {
        eprintln!("beatgrid-inspect: {error}");
        std::process::exit(2);
    }
}
