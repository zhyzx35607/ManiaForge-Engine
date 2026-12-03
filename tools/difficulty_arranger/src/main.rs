use std::env;

fn main() {
    if let Err(error) =
        maniaforge_difficulty_arranger::run(&env::args().skip(1).collect::<Vec<_>>())
    {
        eprintln!("difficulty-arranger: {error}");
        std::process::exit(2);
    }
}
