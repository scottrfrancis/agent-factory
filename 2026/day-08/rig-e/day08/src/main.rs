/// Part 2 protocol change: this is added to the "Password start" value.
const PART2_OFFSET: u64 = 100_000_000_000_000;

fn main() {
    let input = std::fs::read_to_string("input.txt").expect("failed to read input.txt");
    let params = common::parse(&input);
    let start = params.start as u64 + PART2_OFFSET;
    println!(
        "{}",
        common::solve_part2(&params.seed, start, params.length as u64)
    );
}
