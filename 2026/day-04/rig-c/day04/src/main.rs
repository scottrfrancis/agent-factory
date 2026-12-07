//! Day 4 part 2: fewest printer instructions for the single giant barcode the whole
//! document describes once its newlines are removed.

fn main() {
    let text = std::fs::read_to_string("input.txt").expect("read input.txt");
    println!("{}", common::giant_min_instructions(&text));
}
