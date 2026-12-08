fn main() {
    let input = std::fs::read_to_string("input.txt").expect("failed to read input.txt");
    println!("{}", common::solve_system(&input, "X"));
}
