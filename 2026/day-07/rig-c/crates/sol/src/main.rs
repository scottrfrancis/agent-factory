//! Reads `input.txt` from the working directory and prints the coordinates of the location
//! named `X` — the giant `X` the barrel of quantum uncertainty was buried under.

use std::fs;

use common::Instructions;

fn main() {
    let text = fs::read_to_string("input.txt").expect("read input.txt from the working directory");
    let doc = Instructions::parse(&text);
    let x = doc.index_of("X").expect("the instructions name a location X");
    let solved = doc.solve_system();
    if !solved.contradictions.is_empty() {
        eprintln!(
            "warning: {} mutually impossible instructions dropped: {:?}",
            solved.contradictions.len(),
            solved
                .contradictions
                .iter()
                .map(|c| doc.names[c.name].clone())
                .collect::<Vec<_>>()
        );
    }
    let p = solved.values[x].unwrap_or_else(|| panic!("X is not determined by the instructions"));
    println!("{p}");
}
