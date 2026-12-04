//! `acceptance`: acceptance suites, their runner and the feedback bounds
//! (docs/plan.md, "Acceptance suite").
//!
//! - [`suite`]: one part's directory of `NN.input` / `NN.expected` pairs and
//!   its `bounds.toml`, read without following symlinks.
//! - [`bounds`]: the answers AoC rejected, and the range they leave open.
//! - [`decimal`]: decimal integers of any size, for answers and bounds.
//! - [`runner`]: runs a binary on every case with a time limit and an output
//!   cap, and checks the real answer against the bounds.
//! - [`container`]: the container command that runs a solution binary off
//!   the host, and the command that stops it.

pub mod bounds;
pub mod container;
pub mod decimal;
pub mod error;
pub mod runner;
pub mod suite;

pub use bounds::{Bounds, Rejection};
pub use container::{container_command, container_stop_command};
pub use error::Error;
pub use runner::{CaseResult, OUTPUT_CAP, Outcome, Report, run_suite, run_suite_with_real};
pub use suite::{Case, Suite};
