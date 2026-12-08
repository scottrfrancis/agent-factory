use std::process::ExitCode;

fn main() -> ExitCode {
    let input = match std::fs::read_to_string("input.txt") {
        Ok(input) => input,
        Err(error) => {
            eprintln!("failed to read input.txt: {error}");
            return ExitCode::FAILURE;
        }
    };

    let instructions = match common::parse(&input) {
        Ok(instructions) => instructions,
        Err(error) => {
            eprintln!("malformed input on line {}: {}", error.line_number, error.line);
            return ExitCode::FAILURE;
        }
    };

    match common::x_location(&instructions) {
        Some(point) => {
            println!("{},{}", point.x, point.y);
            ExitCode::SUCCESS
        }
        None => {
            eprintln!("X could not be determined");
            ExitCode::FAILURE
        }
    }
}
