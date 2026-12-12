//! Day 11, part 2.
//!
//! The program maps a location ID to an item number; part 2 inverts it. Read
//! the logistics program from `input.txt` in the working directory and count
//! how many integer start values leave the target item number in the
//! accumulator — the answer alone, as a plain signed decimal integer, on
//! stdout. If the input is missing or unparseable, print nothing on stdout and
//! exit with a non-zero status.

use common::{count_preimage, parse};

/// The item number of the hard copy, from the problem statement: the value the
/// program must end with, passed in rather than baked into the solver.
const TARGET: i128 = 2026;

fn main() {
    if let Err(message) = solve() {
        eprintln!("day11: {message}");
        std::process::exit(1);
    }
}

fn solve() -> Result<(), String> {
    let text = std::fs::read_to_string("input.txt")
        .map_err(|e| format!("cannot read input.txt: {e}"))?;
    let program = parse(&text).map_err(|e| e.to_string())?;
    println!("{}", count_preimage(&program, TARGET));
    Ok(())
}
