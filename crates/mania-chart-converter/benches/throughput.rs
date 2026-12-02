use mania_chart_converter::{convert, Format, LossPolicy};
use std::time::Instant;

fn main() {
    let mut source=String::from("osu file format v14\n[General]\nMode:3\n[Difficulty]\nCircleSize:4\n[TimingPoints]\n0,500,4,2,0,100,1,0\n[HitObjects]\n");
    for i in 0..100_000 {
        source.push_str(&format!("64,192,{},1,0\n", i * 10));
    }
    let start = Instant::now();
    let (json, report) =
        convert(&source, Format::Osu, Format::Json, LossPolicy::default()).unwrap();
    let elapsed = start.elapsed();
    println!(
        "converted {} notes to {} JSON bytes in {:.2?} ({:.0} notes/s)",
        report.chart.hit_objects.len(),
        json.len(),
        elapsed,
        report.chart.hit_objects.len() as f64 / elapsed.as_secs_f64()
    );
}
