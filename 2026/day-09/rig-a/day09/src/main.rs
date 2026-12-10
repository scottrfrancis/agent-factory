fn main() {
    let input = match std::fs::read_to_string("input.txt") {
        Ok(s) => s,
        Err(_) => std::process::exit(1),
    };
    match common::solve_loop(&input) {
        Some(ans) => println!("{ans}"),
        None => std::process::exit(1),
    }
}
