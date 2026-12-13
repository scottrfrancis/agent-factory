use std::fs;

fn main() {
    let input = fs::read_to_string("input.txt").expect("Failed to read input.txt");
    let program = common::parse_input(&input);
    let result = common::find_preimage_count(&program, 2026);
    println!("{}", result);
}