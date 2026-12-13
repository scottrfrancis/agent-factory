use std::process::exit;

fn main() {
    let text = match std::fs::read_to_string("input.txt") {
        Ok(t) => t,
        Err(_) => exit(1),
    };
    let sch = common::parse_schematic(&text);
    match common::solve(&sch, 'T', 8) {
        Some(d) => println!("{d}"),
        None => exit(1),
    }
}
