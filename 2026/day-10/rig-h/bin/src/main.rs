use std::fs;

fn main() {
    let input = fs::read_to_string("input.txt").expect("Failed to read input.txt");
    let regions = common::parse_input(&input);

    let product: u64 = regions
        .iter()
        .map(|r| common::min_steps_for_region(r).expect("Could not solve region"))
        .product();

    println!("{}", product);
}
