fn main() {
    if let Err(error) = mania_beatgrid::cli::run(Some("propose")) {
        eprintln!("beatgrid-propose: {error}");
        std::process::exit(2);
    }
}
