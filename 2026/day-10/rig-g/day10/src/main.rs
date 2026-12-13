use std::env;

fn main() {
    let input = env::args()
        .nth(1)
        .map(|p| std::fs::read_to_string(&p).unwrap())
        .unwrap_or_else(|| std::fs::read_to_string("input.txt").unwrap());

    match day10::solve(&input) {
        Some(answer) => println!("{}", answer),
        None => std::process::exit(1),
    }
}
