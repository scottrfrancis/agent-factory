//! Reads `input.txt` from the working directory and prints the product of the per-region minimum
//! broadcast instruction counts, alone on stdout.

fn main() {
    let text = match std::fs::read_to_string("input.txt") {
        Ok(text) => text,
        Err(_) => std::process::exit(1),
    };
    match common::broadcast_product_of_regions(&text) {
        Some(answer) => println!("{answer}"),
        None => std::process::exit(1),
    }
}
