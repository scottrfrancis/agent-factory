use std::io::Write as _;

fn main() {
    let text = std::fs::read_to_string("input.txt").expect("read input.txt");
    let stdout = std::io::stdout();
    writeln!(stdout.lock(), "{}", common::giant_instructions(&text)).unwrap();
}
