use std::process::ExitCode;

use common::{fewest_steps, parse};

const EXPANSIONS: u32 = 8;

fn main() -> ExitCode {
    let Ok(text) = std::fs::read_to_string("input.txt") else {
        return ExitCode::FAILURE;
    };
    match parse(&text).and_then(|s| fewest_steps(&s, EXPANSIONS)) {
        Ok(steps) => {
            println!("{steps}");
            ExitCode::SUCCESS
        }
        Err(_) => ExitCode::FAILURE,
    }
}
