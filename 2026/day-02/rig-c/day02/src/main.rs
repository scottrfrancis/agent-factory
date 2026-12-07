use std::error::Error;
use std::process::ExitCode;

fn run() -> Result<u64, Box<dyn Error>> {
    let program = std::fs::read_to_string("input.txt")?;
    Ok(common::rearranged_distance(&program)?)
}

fn main() -> ExitCode {
    match run() {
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
