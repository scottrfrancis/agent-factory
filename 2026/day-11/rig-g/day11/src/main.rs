use std::fs;

fn main() {
    let input = fs::read_to_string("input.txt").expect("read input.txt");
    let program = common::parse_program(&input);
    let result = common::count_preimages(&program, 2026);
    println!("{}", result);
}

