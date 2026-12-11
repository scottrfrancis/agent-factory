use std::process::ExitCode;

fn main() -> ExitCode {
    let input = match std::fs::read_to_string("input.txt") {
        Ok(s) => s,
        Err(_) => return ExitCode::FAILURE,
    };
    match common::solve2(&input) {
        Ok(answer) => {
            println!("{answer}");
            ExitCode::SUCCESS
        }
        Err(_) => ExitCode::FAILURE,
    }
}
