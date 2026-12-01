use mania_difficulty::calculate;
use mania_parser::parse;
use std::{env, fs};
fn main() {
    if let Err(e) = run() {
        eprintln!("maniaforge: {e}");
        std::process::exit(2)
    }
}
fn run() -> Result<(), Box<dyn std::error::Error>> {
    let a: Vec<String> = env::args().collect();
    if a.len() < 3 {
        return Err(
            "usage: maniaforge inspect|sr|pp|batch-scan FILE.osu [--json] | bench [OBJECTS]".into(),
        );
    }
    if a[1] == "bench" {
        let n = a
            .get(2)
            .and_then(|x| x.parse::<usize>().ok())
            .unwrap_or(10000);
        let mut s = String::from("[General]\nMode:3\n[Difficulty]\nCircleSize:4\n[HitObjects]\n");
        for i in 0..n {
            s.push_str(&format!("64,192,{},1,0\n", i * 100));
        }
        let c = parse(&s)?;
        println!(
            "generated {} objects; {:.3} stars",
            n,
            calculate(&c).star_rating
        );
        return Ok(());
    }
    let text = fs::read_to_string(&a[2])?;
    let c = parse(&text)?;
    let d = calculate(&c);
    match a[1].as_str() {
        "inspect" => {
            if a.iter().any(|x| x == "--json") {
                println!("{}", serde_json::to_string_pretty(&c)?)
            } else {
                println!(
                    "{} [{}K] · {} objects · {} timing points",
                    c.metadata.title,
                    c.keys,
                    c.hit_objects.len(),
                    c.timing_points.len()
                )
            }
        }
        "sr" => println!("{:.4}", d.star_rating),
        "pp" => println!("{:.2}", d.pp),
        "batch-scan" => println!(
            "file,keys,objects,sr,pp\n{},{},{},{:.4},{:.2}",
            a[2],
            c.keys,
            c.hit_objects.len(),
            d.star_rating,
            d.pp
        ),
        _ => return Err("unknown command".into()),
    }
    Ok(())
}
