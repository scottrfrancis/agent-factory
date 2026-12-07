use common::{parse, rearranged_total};

fn main() {
    let input = std::fs::read_to_string("input.txt").expect("read input.txt");
    let program = parse(&input).expect("parse program");
    println!("{}", rearranged_total(&program));
}
