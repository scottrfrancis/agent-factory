//! Day 9, part 2: a mainboard whose traces must form a single circuit.
//!
//! Propagation pins down most of the lost traces; the rest follow from the one thing
//! the board as a whole has to satisfy — every trace on it belongs to one closed loop,
//! which runs through every cell that is not an obstruction. That is a Hamiltonian
//! cycle over those cells, so the search behind the propagated domains fills in what
//! is left, and the answer is the print time of the finished board.

use std::fs;
use std::process::ExitCode;

use common::peaceful_parlor::parse;

fn main() -> ExitCode {
    match total_print_time() {
        Ok(total) => {
            println!("{total}");
            ExitCode::SUCCESS
        }
        Err(problem) => {
            eprintln!("day09: {problem}");
            ExitCode::FAILURE
        }
    }
}

fn total_print_time() -> Result<u64, String> {
    let input = fs::read_to_string("input.txt").map_err(|why| format!("cannot read input.txt: {why}"))?;
    let board = parse(&input).map_err(|why| why.to_string())?;
    let repaired = board.full_circuit().map_err(|why| why.to_string())?;
    Ok(repaired.print_time())
}
