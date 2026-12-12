fn main() {
    let text = std::fs::read_to_string("input.txt").expect("read input.txt");
    // Part 2: the barrel lies under the location named `X`, which no chain of
    // instructions reaches directly; the whole instruction set pins it.
    let point = common::solve_linear(&text, "X").expect("solve X");
    println!("{point}");
}
