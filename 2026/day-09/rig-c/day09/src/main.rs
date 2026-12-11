use std::process::exit;

fn main() {
    let text = match std::fs::read_to_string("input.txt") {
        Ok(t) => t,
        Err(e) => {
            eprintln!("cannot read input.txt: {}", e);
            exit(2);
        }
    };
    let board = match mainboard::parse(&text) {
        Some(b) => b,
        None => {
            eprintln!("cannot parse input.txt");
            exit(2);
        }
    };
    match mainboard::solve_and_cost(&board) {
        Some(cost) => println!("{}", cost),
        None => {
            eprintln!("no repair found");
            exit(3);
        }
    }
}
