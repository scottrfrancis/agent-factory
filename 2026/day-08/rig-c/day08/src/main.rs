use common::{parse, solve_part2};

fn main() {
    let text = std::fs::read_to_string("input.txt").expect("read input.txt");
    println!("{}", solve_part2(&parse(&text).expect("parse input")));
}
