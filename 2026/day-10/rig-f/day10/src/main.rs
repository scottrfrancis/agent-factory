fn main() {
    let text = match std::fs::read_to_string("input.txt") {
        Ok(text) => text,
        Err(_) => std::process::exit(1),
    };

    match common::product_of_region_minima(&text) {
        Some(answer) => println!("{answer}"),
        None => std::process::exit(1),
    }
}
