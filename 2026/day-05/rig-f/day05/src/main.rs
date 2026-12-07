fn main() {
    let input = std::fs::read_to_string("input.txt").expect("failed to read input.txt");
    match common::solve_capped(&input, common::MAX_DIGITS) {
        Ok(answer) => println!("{answer}"),
        Err(error) => {
            eprintln!("day05: {error}");
            std::process::exit(1);
        }
    }
}
