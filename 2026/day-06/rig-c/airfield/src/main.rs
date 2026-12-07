//! Prints the coordinates of light 2026 once the grid is oriented by the three anchors.

use common::{LightId, Point};

/// The setup coordinates the lighting system must be placed in.
const ANCHORS: &[(LightId, Point)] = &[(1, [47, 30]), (2, [29, 59]), (3, [56, 35])];

/// The light the Elves want the coordinates of.
const QUERY: LightId = 2026;

fn main() {
    let manual =
        std::fs::read_to_string("input.txt").expect("read input.txt from the working directory");
    let [x, y] = common::position_of(&manual, ANCHORS, QUERY)
        .expect("the anchors do not orient the grid");
    println!("{x},{y}");
}
