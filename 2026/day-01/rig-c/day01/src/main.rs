//! Advent of Code 2026, Day 1 (Dusty Shed), part 2.
//!
//! Reads `input.txt` from the working directory and prints the product of the
//! three least common container IDs, and nothing else.

use common::{bottom_product, parse_ids};

const K: usize = 3;

fn main() {
    let text = std::fs::read_to_string("input.txt").expect("read input.txt from cwd");
    let ids = parse_ids(&text);
    match bottom_product(&ids, K) {
        Some(product) => println!("{product}"),
        None => panic!("fewer than {K} distinct IDs in the input"),
    }
}
