use std::fs;

fn main() {
    let input = fs::read_to_string("input.txt").expect("input.txt must be readable");
    let grid = common::parse(&input);
    println!("{}", common::count_squares(&grid));
}
