fn main() {
    let input = std::fs::read_to_string("input.txt").expect("failed to read input.txt");
    match common::solve_least_common(&input) {
        Some(answer) => println!("{answer}"),
        None => {
            eprintln!("input does not contain three distinct IDs");
            std::process::exit(1);
        }
    }
}
