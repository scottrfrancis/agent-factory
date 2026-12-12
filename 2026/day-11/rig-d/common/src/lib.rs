//! Shared plumbing for the Advent of Code 2026 solutions.
//!
//! Every day's binary has the same shape: read `input.txt` from the working
//! directory (or one path given on the command line), turn the source text into
//! the answer text, print the answer and nothing else. Anything that goes wrong
//! is reported on stderr with a non-zero status — a partial or guessed answer is
//! never printed.

use std::process::ExitCode;

/// Read `path` into a `String` with a uniform error message.
pub fn read_input(path: &str) -> Result<String, String> {
    std::fs::read_to_string(path).map_err(|e| format!("cannot read {path}: {e}"))
}

/// Run the standard CLI shape: optional single argument overriding
/// `default_input`, `solve` mapping the input text to the answer text.
///
/// On success the answer is printed alone; on failure nothing is printed on
/// stdout, the message goes to stderr and the exit status is non-zero.
pub fn cli(
    default_input: &str,
    solve: impl FnOnce(&str) -> Result<String, String>,
) -> ExitCode {
    let mut args = std::env::args().skip(1);
    let path = match args.next() {
        Some(path) => path,
        None => default_input.to_owned(),
    };
    if let Some(extra) = args.next() {
        eprintln!("usage: expected at most one INPUT argument, got extra {extra:?}");
        return ExitCode::FAILURE;
    }

    match read_input(&path).and_then(|source| solve(&source)) {
        Ok(answer) => {
            println!("{answer}");
            ExitCode::SUCCESS
        }
        Err(message) => {
            eprintln!("{message}");
            ExitCode::FAILURE
        }
    }
}
