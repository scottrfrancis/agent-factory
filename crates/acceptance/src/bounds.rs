//! The feedback bounds: every answer AoC called too high, too low or wrong,
//! and the check a new answer must pass before it is submitted.

use serde::{Deserialize, Serialize};

use crate::Error;

/// How AoC rejected an answer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Rejection {
    TooHigh,
    TooLow,
    Wrong,
}

/// The rejected answers for one part, as stored in `bounds.toml`.
#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Bounds {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    too_high: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    too_low: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    wrong: Vec<String>,
}

fn numeric(answer: &str) -> Option<i64> {
    answer.trim().parse().ok()
}

impl Bounds {
    /// Parses `bounds.toml`. Every key is optional; unknown keys are rejected.
    pub fn parse(text: &str) -> Result<Bounds, Error> {
        toml::from_str(text).map_err(|e| Error::BoundsFormat(e.to_string()))
    }

    /// Renders the bounds as TOML that [`Bounds::parse`] reads back.
    pub fn render(&self) -> String {
        toml::to_string(self).expect("string arrays always serialise")
    }

    /// Adds an answer AoC rejected. Recording the same rejection twice is a
    /// no-op.
    pub fn record(&mut self, rejection: Rejection, answer: &str) {
        let list = match rejection {
            Rejection::TooHigh => &mut self.too_high,
            Rejection::TooLow => &mut self.too_low,
            Rejection::Wrong => &mut self.wrong,
        };
        let answer = answer.trim().to_string();
        if !list.contains(&answer) {
            list.push(answer);
        }
    }

    /// The largest too-low answer: an exclusive lower limit.
    pub fn low(&self) -> Option<i64> {
        self.too_low.iter().filter_map(|a| numeric(a)).max()
    }

    /// The smallest too-high answer: an exclusive upper limit.
    pub fn high(&self) -> Option<i64> {
        self.too_high.iter().filter_map(|a| numeric(a)).min()
    }

    /// Checks an answer against the bounds. A numeric answer must lie strictly
    /// inside the open range and differ from every rejected answer; a
    /// non-numeric answer only has to differ from every rejected answer.
    pub fn check(&self, answer: &str) -> Result<(), Error> {
        let answer = answer.trim();
        let rejected = self.too_high.iter().chain(&self.too_low).chain(&self.wrong);
        for r in rejected {
            if r == answer || (numeric(r).is_some() && numeric(r) == numeric(answer)) {
                return Err(Error::AlreadyRejected(answer.to_string()));
            }
        }
        if let Some(n) = numeric(answer) {
            if let Some(high) = self.high().filter(|&h| n >= h) {
                return Err(Error::TooHigh { answer: answer.to_string(), limit: high.to_string() });
            }
            if let Some(low) = self.low().filter(|&l| n <= l) {
                return Err(Error::TooLow { answer: answer.to_string(), limit: low.to_string() });
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recording_twice_keeps_one_entry() {
        let mut b = Bounds::default();
        b.record(Rejection::Wrong, "7");
        b.record(Rejection::Wrong, " 7 ");
        assert_eq!(b.wrong, ["7"]);
    }

    #[test]
    fn numeric_equality_ignores_leading_zeros() {
        let mut b = Bounds::default();
        b.record(Rejection::Wrong, "42");
        assert!(b.check("042").is_err());
    }

    #[test]
    fn empty_bounds_render_to_text_that_parses() {
        let b = Bounds::default();
        assert_eq!(Bounds::parse(&b.render()).unwrap(), b);
    }

    #[test]
    fn a_non_array_value_is_rejected() {
        assert!(Bounds::parse("wrong = \"1\"\n").is_err());
    }
}
