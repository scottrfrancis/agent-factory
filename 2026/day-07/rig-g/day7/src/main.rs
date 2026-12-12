use std::env;
use std::fs;

fn main() {
    let args: Vec<String> = env::args().collect();
    let path = if args.len() > 1 {
        args[1].clone()
    } else {
        "input.txt".to_string()
    };

    let input = fs::read_to_string(&path).expect("Cannot read input file");
    let locations = common::parse(&input);
    let resolved = common::resolve(&locations);

    if let Some((x, y)) = resolved.get("X") {
        println!("X,{},{}", x, y);
    } else {
        eprintln!("X not found!");
    }
}
