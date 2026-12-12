use std::fs;
use std::process::ExitCode;

fn main() -> ExitCode {
    let text = match fs::read_to_string("input.txt") {
        Ok(text) => text,
        Err(err) => {
            eprintln!("day11: cannot read input.txt: {err}");
            return ExitCode::FAILURE;
        }
    };
    match common::parse(&text) {
        Ok(program) => {
            println!("{}", common::count_preimage(&program, common::PART2_TARGET));
            ExitCode::SUCCESS
        }
        Err(err) => {
            eprintln!("day11: {err}");
            ExitCode::FAILURE
        }
    }
}
