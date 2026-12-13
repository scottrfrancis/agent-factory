use std::fs;
use std::process::ExitCode;

fn main() -> ExitCode {
    let Ok(input) = fs::read_to_string("input.txt") else {
        return ExitCode::FAILURE;
    };
    match common::try_solve(&input, 8) {
        Ok(answer) => {
            println!("{answer}");
            ExitCode::SUCCESS
        }
        Err(_) => ExitCode::FAILURE,
    }
}
