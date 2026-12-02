use mania_pattern_classifier::{
    fixtures,
    windowed::{self, Config},
};
use std::time::Instant;

fn main() {
    for (name, chart) in [
        ("sparse", fixtures::generate("sparse", 20_000).unwrap()),
        ("dense", fixtures::generate("dense", 20_000).unwrap()),
        (
            "adversarial",
            fixtures::generate("adversarial", 20_000).unwrap(),
        ),
    ] {
        let start = Instant::now();
        let report = windowed::classify(&chart, &Config::default()).unwrap();
        println!(
            "{name}: {} events, {} windows, {:.2?}",
            chart.hit_objects.len(),
            report.windows.len(),
            start.elapsed()
        );
    }
}
