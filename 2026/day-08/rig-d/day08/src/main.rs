use std::fs;

use common::{PART2_OFFSET, Params, password_at};

fn main() {
    let input = fs::read_to_string("input.txt").expect("input.txt in the working directory");
    let Params { seed, start, len } = common::parse(&input);
    println!("{}", password_at(&seed, start as u64 + PART2_OFFSET, len));
}
