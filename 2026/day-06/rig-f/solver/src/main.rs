fn main() {
    let input = std::fs::read_to_string("input.txt").expect("failed to read input.txt");
    let graph = common::parse(&input);
    println!("{}", common::center_light(&graph));
}
