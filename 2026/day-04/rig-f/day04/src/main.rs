use std::fs;

fn main() {
    let input = fs::read_to_string("input.txt").expect("failed to read input.txt");
    println!("{}", common::joined_instructions(&input));
}
