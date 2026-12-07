use std::process::ExitCode;

fn main() -> ExitCode {
    let input = match std::fs::read_to_string("input.txt") {
        Ok(s) => s,
        Err(e) => {
            eprintln!("cannot read input.txt: {e}");
            return ExitCode::FAILURE;
        }
    };
    match common::oriented_position(&input) {
        Ok((x, y)) => {
            println!("{x},{y}");
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("error: {e}");
            ExitCode::FAILURE
        }
    }
}
