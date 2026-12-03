fn main() {
    if let Err(error) = mania_beatgrid::cli::run(Some("verify")) {
        eprintln!("beatgrid-verify: {error}");
        std::process::exit(2);
    }
}
