use std::fs;

fn main() {
    let manual = fs::read_to_string("input.txt").expect("failed to read input.txt");
    println!("{}", common::middle_light(&manual));
}
