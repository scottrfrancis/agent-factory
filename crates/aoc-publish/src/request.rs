//! The helper's arguments, a fixed allow list: none for the nightly run, or
//! `backfill D` for a past day.

use crate::clock::{day_over_at, due_day};

/// What the helper was asked to publish.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Request {
    /// The day that ended at the last unlock.
    Nightly,
    /// A past day, 1 to 25.
    Backfill(u8),
}

impl Request {
    /// `[]` is [`Request::Nightly`]; `["backfill", D]`, with `D` one or two
    /// decimal digits naming a day from 1 to 25 (`5` or `05`), is
    /// [`Request::Backfill`]. Anything else is `None`.
    pub fn parse(args: &[String]) -> Option<Request> {
        match args {
            [] => Some(Request::Nightly),
            [word, day] if word == "backfill" => parse_day(day).map(Request::Backfill),
            _ => None,
        }
    }

    /// As [`Request::parse`], for the process's arguments: one that is not
    /// UTF-8 is refused.
    pub fn parse_os(args: Vec<std::ffi::OsString>) -> Option<Request> {
        let args: Option<Vec<String>> = args.into_iter().map(|a| a.into_string().ok()).collect();
        Request::parse(&args?)
    }

    /// The day this request publishes at `now`, or `None` when that day is
    /// not over: for the nightly run, the day whose publication falls due in
    /// the unlock period holding `now`.
    pub fn day(self, now: i64) -> Option<u8> {
        match self {
            Request::Nightly => due_day(now),
            Request::Backfill(day) => (now >= day_over_at(day)).then_some(day),
        }
    }
}

/// `nightly`, or `backfill DD` with the day in two digits: the request as
/// the failure log names it.
impl std::fmt::Display for Request {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Request::Nightly => f.write_str("nightly"),
            Request::Backfill(day) => write!(f, "backfill {day:02}"),
        }
    }
}

/// One or two ASCII digits naming 1 to 25.
fn parse_day(s: &str) -> Option<u8> {
    if !(1..=2).contains(&s.len()) || !s.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    s.parse::<u8>().ok().filter(|d| (1..=25).contains(d))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(a: &[&str]) -> Vec<String> {
        a.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn no_argument_is_the_nightly_run() {
        assert_eq!(Request::parse(&[]), Some(Request::Nightly));
    }

    #[test]
    fn backfill_takes_one_or_two_digits_from_1_to_25() {
        for (d, want) in [("1", 1), ("01", 1), ("5", 5), ("05", 5), ("9", 9), ("10", 10), ("25", 25)] {
            assert_eq!(Request::parse(&args(&["backfill", d])), Some(Request::Backfill(want)), "{d}");
        }
    }

    #[test]
    fn anything_else_is_refused() {
        for a in [
            vec!["backfill"],
            vec!["backfill", "0"],
            vec!["backfill", "00"],
            vec!["backfill", "26"],
            vec!["backfill", "99"],
            vec!["backfill", "005"],
            vec!["backfill", "+5"],
            vec!["backfill", " 5"],
            vec!["backfill", "-1"],
            vec!["backfill", "٥"],
            vec!["backfill", ""],
            vec!["backfill", "5", "6"],
            vec!["Backfill", "5"],
            vec!["5"],
        ] {
            assert_eq!(Request::parse(&args(&a)), None, "{a:?}");
        }
    }

    #[test]
    fn os_arguments_read_as_text_and_any_that_is_not_utf8_is_refused() {
        use std::ffi::OsString;
        use std::os::unix::ffi::OsStringExt;
        let os = |a: &[&str]| a.iter().map(OsString::from).collect::<Vec<_>>();
        assert_eq!(Request::parse_os(Vec::new()), Some(Request::Nightly));
        assert_eq!(Request::parse_os(os(&["backfill", "05"])), Some(Request::Backfill(5)));
        assert_eq!(Request::parse_os(os(&["backfill", "26"])), None);
        let bad = vec![OsString::from("backfill"), OsString::from_vec(vec![0x35, 0xff])];
        assert_eq!(Request::parse_os(bad), None);
        assert_eq!(Request::parse_os(vec![OsString::from_vec(vec![0xff])]), None);
    }

    #[test]
    fn a_request_reads_as_nightly_or_backfill_with_two_digits() {
        assert_eq!(Request::Nightly.to_string(), "nightly");
        assert_eq!(Request::Backfill(5).to_string(), "backfill 05");
        assert_eq!(Request::Backfill(12).to_string(), "backfill 12");
    }

    #[test]
    fn the_nightly_run_takes_the_day_due() {
        assert_eq!(Request::Nightly.day(day_over_at(5)), Some(5));
        assert_eq!(Request::Nightly.day(day_over_at(6) - 1), Some(5));
        assert_eq!(Request::Nightly.day(day_over_at(1) - 1), None);
    }

    #[test]
    fn a_backfill_takes_its_day_once_it_is_over_and_ever_after() {
        assert_eq!(Request::Backfill(4).day(day_over_at(4) - 1), None);
        assert_eq!(Request::Backfill(4).day(day_over_at(4)), Some(4));
        assert_eq!(Request::Backfill(4).day(day_over_at(25) + 30 * 86_400), Some(4));
    }
}
