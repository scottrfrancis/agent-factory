use std::process::ExitCode;

fn main() -> ExitCode {
    let Ok(text) = std::fs::read_to_string("input.txt") else { return ExitCode::FAILURE };
    match common::solve2(&text) {
        Ok(v) => { println!("{v}"); ExitCode::SUCCESS }
        Err(e) => { eprintln!("{e}"); ExitCode::FAILURE }
    }
}
