use std::fs;
use std::process::ExitCode;

fn main() -> ExitCode {
    let input = match fs::read_to_string("input.txt") {
        Ok(s) => s,
        Err(e) => {
            eprintln!("cannot read input.txt: {e}");
            return ExitCode::FAILURE;
        }
    };
    match common::solve_part2(&input) {
        Ok(answer) => {
            println!("{answer}");
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("error: {e}");
            ExitCode::FAILURE
        }
    }
}
