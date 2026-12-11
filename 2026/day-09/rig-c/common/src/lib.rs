//! Peaceful Parlor mainboard: parsing, tile tables and the two repairs.

pub mod board;
pub mod solver;

pub use board::{cost_of_pieces, parse, tile_base, tile_cost, tile_dirs, tile_of, Board};
pub use solver::{part1_board, part1_cost, solve_and_cost, solve_board, solve_report, solve_up_to};
