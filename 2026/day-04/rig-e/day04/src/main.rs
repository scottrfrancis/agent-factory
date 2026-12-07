use std::fs;

fn main() {
    let input = fs::read_to_string("input.txt").expect("input.txt must exist");
    println!("{}", common::joined_min_instructions(&input));
}
