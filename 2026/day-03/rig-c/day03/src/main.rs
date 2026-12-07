use std::{fs, process};

fn main() {
    let input = match fs::read_to_string("input.txt") {
        Ok(text) => text,
        Err(e) => {
            eprintln!("failed to read input.txt: {e}");
            process::exit(1);
        }
    };
    println!("{}", common::count_all_squares(&common::parse(&input)));
}
