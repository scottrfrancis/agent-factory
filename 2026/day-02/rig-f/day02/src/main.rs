fn main() {
    let program = std::fs::read_to_string("input.txt").expect("failed to read input.txt");
    let answer = common::rearranged_travel_distance(program.trim());
    println!("{answer}");
}
