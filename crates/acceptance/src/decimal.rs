//! Decimal integers of any size, for answers and bounds: an optional `-` and
//! 1 to [`MAX_DIGITS`] ASCII digits. They are compared by sign, length and
//! digits, never through a fixed-width integer, so an answer above 2^63 is
//! still checked against the bounds.

use std::cmp::Ordering;
use std::fmt;

/// The most digits a numeric answer or bound may have.
pub const MAX_DIGITS: usize = 64;

/// A decimal integer, kept normalised: no leading zeros and no negative zero.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Decimal {
    negative: bool,
    /// The magnitude's digits, without leading zeros; `"0"` for zero.
    digits: String,
}

impl Decimal {
    /// Parses `text` exactly, with no surrounding whitespace. Anything other
    /// than an optional `-` and 1 to [`MAX_DIGITS`] ASCII digits is `None`.
    pub fn parse(text: &str) -> Option<Decimal> {
        let (negative, digits) = match text.strip_prefix('-') {
            Some(rest) => (true, rest),
            None => (false, text),
        };
        if digits.is_empty()
            || digits.len() > MAX_DIGITS
            || !digits.bytes().all(|b| b.is_ascii_digit())
        {
            return None;
        }
        let trimmed = digits.trim_start_matches('0');
        let digits = if trimmed.is_empty() { "0" } else { trimmed };
        Some(Decimal { negative: negative && digits != "0", digits: digits.to_string() })
    }

    /// The value as an `i64`, when it fits.
    pub fn to_i64(&self) -> Option<i64> {
        self.to_string().parse().ok()
    }

    fn cmp_magnitude(&self, other: &Decimal) -> Ordering {
        self.digits
            .len()
            .cmp(&other.digits.len())
            .then_with(|| self.digits.as_bytes().cmp(other.digits.as_bytes()))
    }
}

impl Ord for Decimal {
    fn cmp(&self, other: &Decimal) -> Ordering {
        match (self.negative, other.negative) {
            (false, true) => Ordering::Greater,
            (true, false) => Ordering::Less,
            (false, false) => self.cmp_magnitude(other),
            (true, true) => other.cmp_magnitude(self),
        }
    }
}

impl PartialOrd for Decimal {
    fn partial_cmp(&self, other: &Decimal) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl fmt::Display for Decimal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.negative {
            f.write_str("-")?;
        }
        f.write_str(&self.digits)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(s: &str) -> Decimal {
        Decimal::parse(s).unwrap()
    }

    #[test]
    fn leading_zeros_and_negative_zero_normalise() {
        assert_eq!(d("007"), d("7"));
        assert_eq!(d("-0"), d("0"));
        assert_eq!(d("-000").to_string(), "0");
        assert_eq!(d("-012").to_string(), "-12");
    }

    #[test]
    fn ordering_is_by_sign_then_length_then_digits() {
        assert!(d("-1") < d("0"));
        assert!(d("99") < d("100"));
        assert!(d("-100") < d("-99"));
        assert!(d("0099") < d("100"));
        assert!(d("9223372036854775808") > d("9223372036854775807"));
    }

    #[test]
    fn malformed_text_is_rejected() {
        for s in ["", "-", "+1", " 1", "1 ", "1.0", "--1", "١", &"1".repeat(65)] {
            assert!(Decimal::parse(s).is_none(), "{s:?}");
        }
        assert!(Decimal::parse(&"1".repeat(64)).is_some());
    }

    #[test]
    fn to_i64_only_when_it_fits() {
        assert_eq!(d("-9223372036854775808").to_i64(), Some(i64::MIN));
        assert_eq!(d("9223372036854775808").to_i64(), None);
    }
}
