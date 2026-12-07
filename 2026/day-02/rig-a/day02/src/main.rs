fn main() {
    let input = std::fs::read_to_string("input.txt").expect("read input.txt");
    println!("{}", common::greedy_distance(&input));
}
