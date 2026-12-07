fn main() {
    let text = std::fs::read_to_string("input.txt").expect("read input.txt from the working directory");
    println!("{}", common::solve_unbounded(&text));
}
