//! Day 11 part 2: count locations containing the desired item.

/// Item number of the official North Pole hard copy of pi.
const ITEM: i128 = 2026;

fn main() {
    let text = match std::fs::read_to_string("input.txt") {
        Ok(text) => text,
        Err(err) => {
            eprintln!("failed to read input.txt: {err}");
            std::process::exit(1);
        }
    };
    let answer = common::location_id_set(&text, ITEM).and_then(|locations| locations.count());
    match answer {
        Ok(count) => println!("{count}"),
        Err(err) => {
            eprintln!("failed to count locations for item {ITEM}: {err}");
            std::process::exit(1);
        }
    }
}
