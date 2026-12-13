//! Day 12 part 1: fewest steps through the recursively expanded workshop.

mod parse;
mod solve;

use std::fmt;

pub use parse::parse;
pub use solve::{fewest_steps, leaf_matrix};

/// "Not connected" marker in a [`Mat`].
pub const INF: u64 = u64::MAX;

/// Interior distances between a room's four doorways, indexed by port `L, R, U, D`.
pub type Mat = [[u64; 4]; 4];

/// Port indices into a [`Mat`].
pub const L: usize = 0;
pub const R: usize = 1;
pub const U: usize = 2;
pub const D: usize = 3;

/// Marker in [`Schematic::index_of`] for a byte that names no room type.
pub const NO_TYPE: u8 = u8::MAX;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    /// The schematic text is malformed or breaks a structural rule.
    Parse(String),
    /// A doorway other than the middle of its side is connected to another doorway,
    /// so the four-port reduction does not hold.
    Liveness(String),
    /// The workshop's left and right doorways are not connected.
    NoPath,
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Parse(m) => write!(f, "parse error: {m}"),
            Error::Liveness(m) => write!(f, "liveness check failed: {m}"),
            Error::NoPath => write!(f, "no path from the left side to the right side"),
        }
    }
}

impl std::error::Error for Error {}

/// A parsed schematic. Room types are dense indices `0..names.len()`.
#[derive(Debug, Clone)]
pub struct Schematic {
    /// Side length of every diagram (odd, at least 3).
    pub n: usize,
    /// Middle index along a side, `n / 2`.
    pub mid: usize,
    /// Type index to name byte.
    pub names: Vec<u8>,
    /// Name byte to type index, or [`NO_TYPE`].
    pub index_of: [u8; 256],
    /// Type index of the workshop room `T`.
    pub top: usize,
    /// Per type: `n*n` child type indices, row-major, for recursive deployment.
    pub rec: Vec<Vec<u8>>,
    /// Per type: `n*n` floor flags, row-major, for mundane deployment.
    pub plain: Vec<Vec<bool>>,
}
