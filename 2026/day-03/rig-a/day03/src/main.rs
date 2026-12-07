fn main() {
    let input = std::fs::read_to_string("input.txt").expect("read input.txt");
    println!("{}", common::count_rotated_squares(&input));
}
