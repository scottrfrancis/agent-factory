//! Advent of Code 2026, day 10, part 1.
//!
//! Reads `input.txt` from the working directory and prints the answer alone.
//! On any failure it prints nothing to stdout and exits non-zero.

use std::process::ExitCode;

fn main() -> ExitCode {
    let input = match std::fs::read_to_string("input.txt") {
        Ok(input) => input,
        Err(e) => {
            eprintln!("day10: cannot read input.txt: {e}");
            return ExitCode::FAILURE;
        }
    };
    match common::solve(&input) {
        Ok(answer) => {
            println!("{answer}");
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("day10: {e}");
            ExitCode::FAILURE
        }
    }
}
