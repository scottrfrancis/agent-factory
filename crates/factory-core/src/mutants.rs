//! The mutation report's rule and format, shared by the controller on dev,
//! which runs `cargo mutants`, and the gate on hasami, which used to.
//!
//! - [`parse_missed`] reads `cargo mutants`' `missed.txt`.
//! - [`critical`] picks the survivors that sit in a parser, a bound or the
//!   runner, which get a hardening issue for Scott to review.
//! - [`hardening_issue`] renders that issue's title and body.

/// A mutant `cargo mutants` made that the tests did not catch.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Mutant {
    pub file: String,
    pub line: u32,
    pub description: String,
}

/// Words in a survivor's file or description that place it in a parser, a
/// bound or the runner.
const CRITICAL_MARKERS: [&str; 6] = ["parse", "bound", "runner", "classify", "filter", "thread.rs"];

/// Reads `cargo mutants`' `missed.txt`, one survivor a line, as
/// `<file>:<line>:<column>: <description>` (the column is optional). Lines
/// that do not fit are skipped.
pub fn parse_missed(text: &str) -> Vec<Mutant> {
    text.lines().filter_map(parse_line).collect()
}

fn parse_line(l: &str) -> Option<Mutant> {
    let (file, rest) = l.trim().split_once(':')?;
    let (line, rest) = rest.split_once(':')?;
    let line: u32 = line.parse().ok()?;
    let rest = match rest.split_once(':') {
        Some((col, desc)) if !col.is_empty() && col.bytes().all(|b| b.is_ascii_digit()) => desc,
        _ => rest,
    };
    let description = rest.trim().to_string();
    (!file.is_empty() && !description.is_empty()).then(|| Mutant { file: file.to_string(), line, description })
}

/// Whether a surviving mutant sits in a parser, a bound or the runner. A
/// survivor in any `src/main.rs` never is: tests never run that wiring code.
pub fn critical(m: &Mutant) -> bool {
    if m.file == "src/main.rs" || m.file.ends_with("/src/main.rs") {
        return false;
    }
    let text = format!("{} {}", m.file, m.description).to_lowercase();
    CRITICAL_MARKERS.iter().any(|w| text.contains(w))
}

/// The hardening issue's title and body for the critical survivors of build
/// `id` at `commit`.
pub fn hardening_issue(id: &str, commit: &str, survivors: &[&Mutant]) -> (String, String) {
    let title = format!("Harden the tests after {id}: surviving mutants");
    let mut body = format!(
        "`cargo mutants` on {id} at {commit} left mutants alive in a parser, a bound or the runner. \
         The build merged; these need tests that kill them.\n\n"
    );
    for m in survivors {
        body.push_str(&format!("- `{}:{}`: {}\n", m.file, m.line, m.description));
    }
    (title, body)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn m(file: &str, d: &str) -> Mutant {
        Mutant { file: file.into(), line: 1, description: d.into() }
    }

    #[test]
    fn missed_lines_parse_with_or_without_a_column() {
        let text = "crates/a/src/lib.rs:12:5: replace >= with > in f\ncrates/b/src/x.rs:7: replace g -> bool with true\n\nnoise\nx:y: z\n";
        assert_eq!(
            parse_missed(text),
            vec![
                Mutant { file: "crates/a/src/lib.rs".into(), line: 12, description: "replace >= with > in f".into() },
                Mutant { file: "crates/b/src/x.rs".into(), line: 7, description: "replace g -> bool with true".into() },
            ]
        );
        assert!(parse_missed("a.rs:3:").is_empty());
    }

    #[test]
    fn survivors_in_parsers_bounds_and_runners_are_critical() {
        assert!(critical(&m("crates/acceptance/src/bounds.rs", "x")));
        assert!(critical(&m("crates/factory-core/src/thread.rs", "x")));
        assert!(critical(&m("crates/x/src/lib.rs", "replace parse_part -> Option<u8> with None")));
        assert!(critical(&m("crates/x/src/lib.rs", "replace Classify::new with Default")));
        assert!(critical(&m("crates/x/src/lib.rs", "replace filter_rows with vec![]")));
        assert!(!critical(&m("crates/x/src/lib.rs", "replace + with - in total")));
        assert!(!critical(&m("src/main.rs", "replace parse_args with Default")));
        assert!(!critical(&m("crates/x/src/main.rs", "replace parse_args with Default")));
        assert!(critical(&m("crates/x/src/main_parse.rs", "x")));
    }

    #[test]
    fn the_issue_lists_each_survivor() {
        let a = m("crates/a/src/parse.rs", "replace f");
        let (title, body) = hardening_issue("B-01", "abc", &[&a]);
        assert_eq!(title, "Harden the tests after B-01: surviving mutants");
        assert!(body.contains("B-01 at abc"));
        assert!(body.ends_with("- `crates/a/src/parse.rs:1`: replace f\n"));
    }
}
