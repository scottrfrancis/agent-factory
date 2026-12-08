fn main() {
    let input = std::fs::read_to_string("input.txt").expect("read input.txt");
    match common::solve_part2(&input) {
        Ok(a) => println!("{a}"),
        Err(e) => {
            eprintln!("error: {e}");
            std::process::exit(1);
        }
    }
}
