fn main() {
    let input = std::fs::read_to_string("input.txt").expect("cannot read input.txt");
    match common::solve_part2(&input) {
        Ok(answer) => println!("{answer}"),
        Err(e) => {
            eprintln!("{e}");
            std::process::exit(1);
        }
    }
}
