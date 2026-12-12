use std::process::ExitCode;

/// The item whose storage locations the puzzle asks to count: every
/// location ID the program maps back to this item number.
const ITEM_NUMBER: i64 = 2026;

fn main() -> ExitCode {
    let input = match std::fs::read_to_string("input.txt") {
        Ok(s) => s,
        Err(e) => {
            eprintln!("error: cannot read input.txt: {e}");
            return ExitCode::FAILURE;
        }
    };
    match common::parse_program(&input) {
        Ok(program) => match common::preimage_intervals(ITEM_NUMBER, &program) {
            Some(intervals) => {
                println!("{}", common::interval_count(&intervals));
                ExitCode::SUCCESS
            }
            // Infinitely many location IDs qualify: no finite answer to print.
            None => {
                eprintln!("error: preimage of item {ITEM_NUMBER} is unbounded");
                ExitCode::FAILURE
            }
        },
        Err(e) => {
            eprintln!("error: {e}");
            ExitCode::FAILURE
        }
    }
}
