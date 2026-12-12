use std::process::exit;
fn main() {
    let text = match std::fs::read_to_string("input.txt") {
        Ok(t) => t,
        Err(e) => { eprintln!("cannot read input.txt: {e}"); exit(1) }
    };
    match common::solve2(&text) {
        Ok(v) => println!("{v}"),
        Err(e) => { eprintln!("{e}"); exit(1) }
    }
}
