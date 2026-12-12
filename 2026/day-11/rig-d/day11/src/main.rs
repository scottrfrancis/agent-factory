//! Day 11 part 2 — count every location ID whose item number is the hard copy
//! of pi. Parsing and the piecewise inversion of the program live in
//! `aoc_day11`; reading and printing live in `aoc_common`.

use std::process::ExitCode;

/// Read `input.txt` from the working directory unless a path is given.
const DEFAULT_INPUT: &str = "input.txt";

/// Item number of the official North Pole hard copy of pi — the program's
/// *output* in part 2.
const TARGET: i128 = 2026;

fn answer(source: &str) -> Result<String, String> {
    let program = aoc_day11::parse(source).map_err(|e| e.to_string())?;
    Ok(aoc_day11::location_count(&program, TARGET).to_string())
}

fn main() -> ExitCode {
    aoc_common::cli(DEFAULT_INPUT, answer)
}
