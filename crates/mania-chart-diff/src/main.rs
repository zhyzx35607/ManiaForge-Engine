use mania_chart_diff::{apply_patch, decode_patch, diff, encode_diff, DiffConfig};
use mania_parser::{parse, serialize};
use std::{env, fs};
fn main() {
    if let Err(e) = run() {
        eprintln!("mania-chart-diff: {e}");
        std::process::exit(2)
    }
}
fn run() -> Result<(), Box<dyn std::error::Error>> {
    let a: Vec<_> = env::args().collect();
    match a.get(1).map(String::as_str){
Some("diff") if a.len()==4=>{let x=parse(&fs::read_to_string(&a[2])?)?;let y=parse(&fs::read_to_string(&a[3])?)?;println!("{}",encode_diff(&diff(&x,&y,DiffConfig::default()))?);},
Some("apply") if a.len()==5=>{let c=parse(&fs::read_to_string(&a[2])?)?;let p=decode_patch(&fs::read_to_string(&a[3])?)?;let out=apply_patch(&c,&p)?;fs::write(&a[4],serialize(&out))?;},
_=>return Err("usage: mania-chart-diff diff SOURCE.osu TARGET.osu | apply SOURCE.osu PATCH.json OUTPUT.osu".into())}
    Ok(())
}
