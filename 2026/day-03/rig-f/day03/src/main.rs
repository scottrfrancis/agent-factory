fn main() {
    let text = std::fs::read_to_string("input.txt").expect("input.txt must exist in the working directory");
    let grid = common::Grid::parse(&text);
    println!("{}", grid.count_rotated_squares());
}
