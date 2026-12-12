//! Advent of Code 2026 - Day 6. Prints the answer of the requested part and nothing else;
//! diagnostics go to stderr. Part 2 is the default: the coordinates of light 2026.

use std::fs;
use std::process;

/// The puzzle's anchor coordinates: light id -> plane coordinates it must land on.
const ANCHORS: [(usize, (i64, i64)); 3] = [(1, (47, 30)), (2, (29, 59)), (3, (56, 35))];

/// The light part 2 asks about.
const TARGET: usize = 2026;

fn report(input: &str) {
    let g = common::parse_input(input);
    let Some(side) = common::grid_side(g.len()) else {
        eprintln!("note: {} lights are not a square grid", g.len());
        return;
    };
    let corner_ids: Vec<usize> =
        common::corners(&g, side).iter().map(|&i| g.ids[i]).collect();
    eprintln!("lights read: {} -> side {side}", g.len());
    eprintln!(
        "degrees: 2x{} 3x{} 4x{}",
        corner_ids.len(),
        g.nodes_with_degree(3).len(),
        g.nodes_with_degree(4).len()
    );
    eprintln!("corners: {corner_ids:?}, wires: {}", g.edges());
    eprintln!("part 1 middle light: {}", common::solve(input));
    let coords = common::embed(&g, side);
    if let Some(anchors) = common::Anchors::build(&g, &coords, &ANCHORS) {
        let orientations = common::agreeing_orientations(&anchors, side as i64);
        eprintln!("anchor orientations that fit: {orientations:?}");
        if let Some(sim) = common::fit_similarity(&anchors) {
            eprintln!("wire spacing squared: {:?}", sim.wire_length_sq());
        }
    }
}

fn run(input: &str, part: usize) -> Option<String> {
    report(input);
    match part {
        1 => Some(common::solve(input).to_string()),
        2 => common::try_solve_part2(input, &ANCHORS, TARGET).map(|p| p.to_string()),
        _ => None,
    }
}

fn main() {
    let mut args = std::env::args().skip(1);
    let mut path = "input.txt".to_string();
    let mut part = 2usize;
    for arg in args.by_ref() {
        if arg == "1" || arg == "2" {
            part = arg.parse().expect("part is 1 or 2");
        } else {
            path = arg;
        }
    }
    let input = match fs::read_to_string(&path) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("error: cannot read {path}: {e}");
            process::exit(1);
        }
    };
    match std::panic::catch_unwind(|| run(&input, part)) {
        Ok(Some(answer)) => println!("{answer}"),
        Ok(None) => {
            eprintln!("error: part {part} is not solvable from this manual and anchors");
            process::exit(1);
        }
        Err(_) => {
            eprintln!("error: solver aborted (see assertion above)");
            process::exit(1);
        }
    }
}
