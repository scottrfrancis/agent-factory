//! `acceptance`: acceptance suites, their runner and the feedback bounds
//! (docs/plan.md, "Acceptance suite").
//!
//! - [`suite`]: one part's directory of `NN.input` / `NN.expected` pairs and
//!   its `bounds.toml`.
//! - [`bounds`]: the answers AoC rejected, and the range they leave open.
//! - [`runner`]: runs a binary on every case with a time limit.

pub mod bounds;
pub mod error;
pub mod runner;
pub mod suite;

pub use bounds::{Bounds, Rejection};
pub use error::Error;
pub use runner::{CaseResult, Outcome, Report, run_suite};
pub use suite::{Case, Suite};
