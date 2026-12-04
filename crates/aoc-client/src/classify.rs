//! Maps an AoC response page to one verdict. The markers follow earlier
//! years' pages; anything else is an error, so the client fails closed.

use crate::Error;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Verdict {
    Right,
    TooHigh,
    TooLow,
    Wrong,
    Wait { seconds: u64 },
    WrongLevel,
}

impl Verdict {
    /// The one verdict word for the page.
    pub fn word(&self) -> &'static str {
        match self {
            Verdict::Right => "right",
            Verdict::TooHigh => "too-high",
            Verdict::TooLow => "too-low",
            Verdict::Wrong => "wrong",
            Verdict::Wait { .. } => "wait",
            Verdict::WrongLevel => "wrong-level",
        }
    }
}

const LOGGED_OUT: [&str; 2] = [
    "please identify yourself",
    "please log in to get your puzzle input",
];
const RIGHT: &str = "that's the right answer";
const NOT_RIGHT: &str = "that's not the right answer";
const TOO_RECENT: &str = "you gave an answer too recently";
const WRONG_LEVEL: &str = "you don't seem to be solving the right level";

pub(crate) fn is_logged_out(page: &str) -> bool {
    let text = normalize(page);
    LOGGED_OUT.iter().any(|m| text.contains(m))
}

/// Classifies a response page. The logged-out page is `Error::LoggedOut`;
/// a page with no known verdict, or more than one, is `Error::Unclassified`.
pub fn classify(page: &str) -> Result<Verdict, Error> {
    let text = normalize(page);
    if LOGGED_OUT.iter().any(|m| text.contains(m)) {
        return Err(Error::LoggedOut);
    }
    let mut found = Vec::new();
    if text.contains(RIGHT) {
        found.push(Verdict::Right);
    }
    if text.contains(NOT_RIGHT) {
        let high = text.contains("too high");
        let low = text.contains("too low");
        found.push(match (high, low) {
            (true, false) => Verdict::TooHigh,
            (false, true) => Verdict::TooLow,
            (false, false) => Verdict::Wrong,
            (true, true) => return unclassified("both too high and too low"),
        });
    }
    if text.contains(TOO_RECENT) {
        match wait_seconds(&text) {
            Some(seconds) => found.push(Verdict::Wait { seconds }),
            None => return unclassified("a wait page without a readable time"),
        }
    }
    if text.contains(WRONG_LEVEL) {
        found.push(Verdict::WrongLevel);
    }
    match found.len() {
        1 => Ok(found.remove(0)),
        0 => unclassified("no known verdict"),
        _ => unclassified("more than one verdict"),
    }
}

fn unclassified<T>(why: &str) -> Result<T, Error> {
    Err(Error::Unclassified(why.to_string()))
}

/// Strips tags, folds whitespace and lowercases, so markers match across
/// markup such as `<span>too high</span>`.
fn normalize(page: &str) -> String {
    let mut text = String::with_capacity(page.len());
    let mut in_tag = false;
    for c in page.chars() {
        match c {
            '<' => in_tag = true,
            '>' if in_tag => {
                in_tag = false;
                text.push(' ');
            }
            _ if !in_tag => text.push(c),
            _ => {}
        }
    }
    let text = text.replace("&#39;", "'").replace('\u{2019}', "'");
    text.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

/// Reads "you have 4m 30s left to wait" as 270 seconds. Units are h, m, s.
fn wait_seconds(text: &str) -> Option<u64> {
    let end = text.find(" left to wait")?;
    let start = text[..end].rfind("you have ")? + "you have ".len();
    let span = &text[start..end];
    let mut total: u64 = 0;
    let mut any = false;
    for token in span.split_whitespace() {
        let (digits, unit) = token.split_at(token.len().checked_sub(1)?);
        if digits.is_empty() || !digits.chars().all(|c| c.is_ascii_digit()) {
            return None;
        }
        let n: u64 = digits.parse().ok()?;
        let factor = match unit {
            "h" => 3600,
            "m" => 60,
            "s" => 1,
            _ => return None,
        };
        total = total.checked_add(n.checked_mul(factor)?)?;
        any = true;
    }
    any.then_some(total)
}
