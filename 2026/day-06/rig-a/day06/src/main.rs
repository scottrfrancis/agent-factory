fn main() {
    let input = std::fs::read_to_string("input.txt").expect("read input.txt");
    let (x, y) = common::locate(&input, [(47, 30), (29, 59), (56, 35)], 2026);
    println!("{x},{y}");
}
