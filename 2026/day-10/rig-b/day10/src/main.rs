use std::process::ExitCode;

fn main() -> ExitCode {
    let input = match std::fs::read_to_string("input.txt") {
        Ok(text) => text,
        Err(err) => {
            eprintln!("cannot read input.txt: {err}");
            return ExitCode::FAILURE;
        }
    };
    match common::solve_broadcast(&input) {
        Ok(answer) => {
            println!("{answer}");
            ExitCode::SUCCESS
        }
        Err(err) => {
            eprintln!("{err}");
            ExitCode::FAILURE
        }
    }
}
