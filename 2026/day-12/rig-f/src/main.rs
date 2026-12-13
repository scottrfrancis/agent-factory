//! Reads the schematic from `input.txt` in the working directory and prints the fewest steps
//! from the front door to the receiving department, and nothing else.

/// The number of substitution rounds the puzzle asks for.
const ROUNDS: usize = 8;

fn main() {
    let text = match std::fs::read_to_string("input.txt") {
        Ok(text) => text,
        Err(_) => std::process::exit(1),
    };
    let schematic = match common::Schematic::parse(&text) {
        Ok(schematic) => schematic,
        Err(_) => std::process::exit(1),
    };
    match common::solve(&schematic, ROUNDS) {
        Some(answer) => println!("{}", answer),
        None => std::process::exit(1),
    }
}
