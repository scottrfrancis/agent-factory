//! `factory-core`: the formats and types shared by the controller on dev.local
//! and the helpers on hasami. B-00 sets up the crate; B-01 fills in the types.

/// The crate version, as recorded in run records.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn version_matches_the_manifest() {
        assert_eq!(VERSION, "0.1.0");
    }
}
