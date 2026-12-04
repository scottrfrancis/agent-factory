//! `acceptance`: acceptance suites, their runner and the feedback bounds
//! (docs/plan.md, "Acceptance suite").
//!
//! - [`suite`]: one part's directory of `NN.input` / `NN.expected` pairs and
//!   its `bounds.toml`, read without following symlinks.
//! - [`bounds`]: the answers AoC rejected, and the range they leave open.
//! - [`decimal`]: decimal integers of any size, for answers and bounds.
//! - [`runner`]: the report of a suite run, its outcomes and the output cap;
//!   the caller runs each case in the container and builds the report.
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
pub use runner::{CaseResult, OUTPUT_CAP, Outcome, Report};
pub use suite::{Case, Suite};
