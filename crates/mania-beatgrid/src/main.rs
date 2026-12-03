fn main() {
    if let Err(error) = mania_beatgrid::cli::run(None) {
        eprintln!("beatgrid: {error}");
        std::process::exit(2);
    }
}
