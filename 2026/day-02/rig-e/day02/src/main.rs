use std::fs;

fn main() {
    let input = fs::read_to_string("input.txt").expect("failed to read input.txt");
    let colors = common::parse(&input);
    println!("{}", common::solve_part2(&colors));
}
