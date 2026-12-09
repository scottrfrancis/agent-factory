use std::fs;
use std::process::ExitCode;

fn main() -> ExitCode {
    let text = match fs::read_to_string("input.txt") {
        Ok(text) => text,
        Err(err) => {
            eprintln!("error: cannot read input.txt: {err}");
            return ExitCode::FAILURE;
        }
    };
    match common::solve_part2(&text) {
        Ok(answer) => {
            println!("{answer}");
            ExitCode::SUCCESS
        }
        Err(err) => {
            eprintln!("error: {err}");
            ExitCode::FAILURE
        }
    }
}
