//! The feedback bounds: every answer AoC called too high, too low or wrong,
//! and the check a new answer must pass before it is submitted.
//!
//! Numeric answers and bounds are [`Decimal`]s of any size, so an answer above
//! 2^63 is still checked against the range.

use serde::{Deserialize, Serialize};

use crate::Error;
use crate::decimal::Decimal;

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

fn numeric(answer: &str) -> Option<Decimal> {
    Decimal::parse(answer.trim())
}

impl Bounds {
    /// Parses `bounds.toml`. Every key is optional; unknown keys are rejected.
    /// Every `too_high` and `too_low` entry must be a decimal integer (an
    /// optional `-` and 1 to 64 digits); `wrong` entries may be any text.
    pub fn parse(text: &str) -> Result<Bounds, Error> {
        let bounds: Bounds =
            toml::from_str(text).map_err(|e| Error::BoundsFormat(e.to_string()))?;
        for (key, list) in [("too_high", &bounds.too_high), ("too_low", &bounds.too_low)] {
            if let Some(bad) = list.iter().find(|a| Decimal::parse(a).is_none()) {
                return Err(Error::BoundsFormat(format!(
                    "{key} entry {bad:?} is not a decimal integer"
                )));
            }
        }
        Ok(bounds)
    }

    /// Renders the bounds as TOML that [`Bounds::parse`] reads back.
    pub fn render(&self) -> String {
        toml::to_string(self).expect("string arrays always serialise")
    }

    /// Adds an answer AoC rejected. Recording the same rejection twice is a
    /// no-op. A too-high or too-low answer that is not a decimal integer takes
    /// no part in the range, and [`Bounds::parse`] rejects its render.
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

    fn low_decimal(&self) -> Option<Decimal> {
        self.too_low.iter().filter_map(|a| numeric(a)).max()
    }

    fn high_decimal(&self) -> Option<Decimal> {
        self.too_high.iter().filter_map(|a| numeric(a)).min()
    }

    /// The largest too-low answer, an exclusive lower limit, when it fits an
    /// `i64`. [`Bounds::low_bound`] gives it at any size.
    pub fn low(&self) -> Option<i64> {
        self.low_decimal()?.to_i64()
    }

    /// The smallest too-high answer, an exclusive upper limit, when it fits an
    /// `i64`. [`Bounds::high_bound`] gives it at any size.
    pub fn high(&self) -> Option<i64> {
        self.high_decimal()?.to_i64()
    }

    /// The largest too-low answer as decimal text, of any size.
    pub fn low_bound(&self) -> Option<String> {
        self.low_decimal().map(|d| d.to_string())
    }

    /// The smallest too-high answer as decimal text, of any size.
    pub fn high_bound(&self) -> Option<String> {
        self.high_decimal().map(|d| d.to_string())
    }

    /// Checks an answer against the bounds. A numeric answer must lie strictly
    /// inside the open range and differ from every rejected answer; a
    /// non-numeric answer only has to differ from every rejected answer.
    pub fn check(&self, answer: &str) -> Result<(), Error> {
        let answer = answer.trim();
        let n = numeric(answer);
        let rejected = self.too_high.iter().chain(&self.too_low).chain(&self.wrong);
        for r in rejected {
            if r.trim() == answer || (n.is_some() && numeric(r) == n) {
                return Err(Error::AlreadyRejected(answer.to_string()));
            }
        }
        if let Some(n) = n {
            if let Some(high) = self.high_decimal().filter(|h| &n >= h) {
                return Err(Error::TooHigh { answer: answer.to_string(), limit: high.to_string() });
            }
            if let Some(low) = self.low_decimal().filter(|l| &n <= l) {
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
    fn low_and_high_are_none_when_the_extreme_does_not_fit_i64() {
        let b = Bounds::parse("too_low = [\"5\", \"9223372036854775808\"]\n").unwrap();
        assert_eq!(b.low(), None);
        assert_eq!(b.low_bound().as_deref(), Some("9223372036854775808"));
    }

    #[test]
    fn a_bound_with_leading_zeros_is_reported_normalised() {
        let b = Bounds::parse("too_high = [\"0042\"]\n").unwrap();
        assert_eq!(b.high_bound().as_deref(), Some("42"));
        assert!(b.check("41").is_ok());
        assert!(b.check("42").is_err());
    }

    #[test]
    fn a_too_high_entry_with_whitespace_is_invalid() {
        assert!(Bounds::parse("too_high = [\" 7\"]\n").is_err());
    }

    #[test]
    fn a_non_array_value_is_rejected() {
        assert!(Bounds::parse("wrong = \"1\"\n").is_err());
    }
}
