fn main() {
    let input = std::fs::read_to_string("input.txt").expect("read input.txt");
    println!("{}", common::solve_part2(&input));
}
