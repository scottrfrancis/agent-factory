use common::{bottom_k_product, parse_ids, read_input};

/// Number of least common IDs the puzzle asks us to multiply together.
const BOTTOM_K: usize = 3;

fn main() {
    let ids = parse_ids(&read_input());
    let answer =
        bottom_k_product(&ids, BOTTOM_K).expect("input has fewer than three distinct IDs");
    println!("{answer}");
}
