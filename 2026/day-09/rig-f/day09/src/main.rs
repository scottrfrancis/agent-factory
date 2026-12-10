fn main() {
    let text = match std::fs::read_to_string("input.txt") {
        Ok(text) => text,
        Err(_) => std::process::exit(1),
    };
    match common::solve_part2(&text) {
        Ok(solution) => println!("{}", solution.total),
        Err(_) => std::process::exit(1),
    }
}
