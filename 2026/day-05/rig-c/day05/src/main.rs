use common::Microwave;

/// The fancy microwave's screen holds at most four digits.
const MAX_DIGITS: usize = 4;

fn main() {
    let text = std::fs::read_to_string("input.txt")
        .expect("read input.txt from the working directory");
    let microwave = Microwave::parse(&text);
    println!("{}", microwave.sum_reachable_within(MAX_DIGITS));
}
