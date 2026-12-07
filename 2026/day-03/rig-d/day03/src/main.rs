use std::process::exit;

fn main() {
    let text = match std::fs::read_to_string("input.txt") {
        Ok(text) => text,
        Err(err) => {
            eprintln!("cannot read input.txt: {err}");
            exit(1);
        }
    };
    println!("{}", common::count_all_squares(&common::parse_grid(&text)));
}
