fn main() {
    let input = std::fs::read_to_string("input.txt").expect("read input.txt");
    let buttons = common::parse(&input);
    println!("{}", common::reachable_sum_capped(&buttons, 9999));
}
