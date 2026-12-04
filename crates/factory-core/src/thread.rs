//! The issue-thread formats of docs/plan.md, "The issue thread": the build
//! issue body, dev's result comment and hasami's verdict comment.
//!
//! Each parser is a data-diode allow list: it accepts a body only from the
//! expected account, with the exact header line and version, each required
//! field once, no unknown field, and every value checked against its pattern.
//! Anything else is an error, which the pollers treat as "not for us".

use crate::error::Error;

/// Scott's account: opens build issues and writes result comments.
pub const SCOTT_ACCOUNT: &str = "scottrfrancis";
/// The bot account on hasami: opens puzzle issues and writes verdict comments.
pub const HASAMI_ACCOUNT: &str = "hasami-scootersoft";

/// The longest answer a comment may carry.
pub const MAX_ANSWER_LEN: usize = 64;

/// Every word a verdict's `result:` may hold.
pub const VERDICT_RESULTS: &[&str] = &[
    "accepted",
    "too-high",
    "too-low",
    "wrong",
    "wait",
    "mismatch",
    "build-failed",
    "tests-failed",
    "not-red",
    "out-of-scope",
];

const BUILD_HEADER: &str = "factory-build v1";
const RESULT_HEADER: &str = "factory-result v1";
const VERDICT_HEADER: &str = "factory-verdict v1";

/// The fields of one block, in the order they appeared, each key at most once.
struct Fields(Vec<(&'static str, String)>);

impl Fields {
    fn take(&mut self, key: &'static str) -> Option<String> {
        let i = self.0.iter().position(|(k, _)| *k == key)?;
        Some(self.0.remove(i).1)
    }

    fn require(&mut self, key: &'static str) -> Result<String, Error> {
        self.take(key).ok_or(Error::MissingField(key))
    }
}

/// What may follow the block once a blank line ends it.
#[derive(Clone, Copy, PartialEq)]
enum After {
    /// Free prose, as in an issue body.
    Prose,
    /// Only blank lines, as in a comment.
    Nothing,
}

fn check_author(author: &str, expected: &'static str) -> Result<(), Error> {
    if author == expected {
        Ok(())
    } else {
        Err(Error::WrongAuthor { expected, found: author.to_string() })
    }
}

fn parse_block(
    body: &str,
    header: &'static str,
    keys: &[&'static str],
    after: After,
) -> Result<Fields, Error> {
    let mut lines = body.lines();
    if lines.next() != Some(header) {
        return Err(Error::WrongHeader { expected: header });
    }
    let mut fields = Fields(Vec::new());
    for line in lines.by_ref() {
        if line.trim().is_empty() {
            break;
        }
        let (key, value) = line
            .split_once(':')
            .ok_or_else(|| Error::MalformedLine(line.to_string()))?;
        let key = keys
            .iter()
            .copied()
            .find(|k| *k == key)
            .ok_or_else(|| Error::UnknownField(key.to_string()))?;
        if fields.0.iter().any(|(k, _)| *k == key) {
            return Err(Error::DuplicateField(key.to_string()));
        }
        let value = value.trim();
        if value.is_empty() {
            return Err(invalid(key, "empty"));
        }
        fields.0.push((key, value.to_string()));
    }
    if after == After::Nothing && lines.any(|l| !l.trim().is_empty()) {
        return Err(Error::TrailingText);
    }
    Ok(fields)
}

fn invalid(field: &'static str, reason: &str) -> Error {
    Error::InvalidValue { field, reason: reason.to_string() }
}

/// A commit hash: exactly 40 lowercase hex characters.
pub fn is_hash(s: &str) -> bool {
    s.len() == 40 && s.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

/// An answer: 1 to 64 characters drawn from ASCII letters, digits, `-` and `,`.
pub fn is_answer(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= MAX_ANSWER_LEN
        && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b',')
}

/// A name such as a rig, a branch or an issue id: printable ASCII, no spaces.
fn is_name(s: &str) -> bool {
    !s.is_empty() && s.bytes().all(|b| b.is_ascii_graphic())
}

fn hash(field: &'static str, v: String) -> Result<String, Error> {
    if is_hash(&v) { Ok(v) } else { Err(invalid(field, "not 40 lowercase hex characters")) }
}

fn answer(field: &'static str, v: String) -> Result<String, Error> {
    if is_answer(&v) {
        Ok(v)
    } else {
        Err(invalid(field, "not 1 to 64 letters, digits, '-' or ','"))
    }
}

fn name(field: &'static str, v: String) -> Result<String, Error> {
    if is_name(&v) { Ok(v) } else { Err(invalid(field, "not printable ASCII without spaces")) }
}

fn forbid(fields: &mut Fields, key: &'static str) -> Result<(), Error> {
    match fields.take(key) {
        Some(_) => Err(Error::ForbiddenField(key)),
        None => Ok(()),
    }
}

/// The block that starts a build issue's body in `agent-factory`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BuildIssue {
    /// The build issue's id, such as `B-05`.
    pub id: String,
    /// The plan section the issue builds, such as `docs/plan.md#controller`.
    pub spec: String,
    /// Ids of the build issues this one waits on; empty when none.
    pub depends_on: Vec<String>,
}

impl BuildIssue {
    /// Parses an issue body written by `author`. Prose may follow the block
    /// after a blank line. `depends-on:` may be left out when there is none.
    pub fn parse(author: &str, body: &str) -> Result<Self, Error> {
        check_author(author, SCOTT_ACCOUNT)?;
        let mut f = parse_block(body, BUILD_HEADER, &["id", "spec", "depends-on"], After::Prose)?;
        let id = build_id("id", f.require("id")?)?;
        let spec = name("spec", f.require("spec")?)?;
        let depends_on = match f.take("depends-on") {
            None => Vec::new(),
            Some(list) => list
                .split(',')
                .map(|d| build_id("depends-on", d.trim().to_string()))
                .collect::<Result<_, _>>()?,
        };
        Ok(Self { id, spec, depends_on })
    }

    /// Renders the block, with `depends-on:` only when there is a dependency.
    pub fn render(&self) -> String {
        let mut out = format!("{BUILD_HEADER}\nid: {}\nspec: {}", self.id, self.spec);
        if !self.depends_on.is_empty() {
            out.push_str(&format!("\ndepends-on: {}", self.depends_on.join(", ")));
        }
        out
    }
}

/// A build issue id: `B-` and one or more digits.
fn build_id(field: &'static str, v: String) -> Result<String, Error> {
    match v.strip_prefix("B-") {
        Some(n) if !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()) => Ok(v),
        _ => Err(invalid(field, "not a build issue id like B-05")),
    }
}

/// dev's result comment, naming one candidate commit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResultComment {
    /// `puzzle` or `build`.
    pub kind: String,
    /// 1 or 2 for a puzzle, `None` for a build.
    pub part: Option<u8>,
    pub rig: String,
    pub branch: String,
    /// The main commit the work started from.
    pub base: String,
    pub commit: String,
    /// The answer, puzzle only.
    pub answer: Option<String>,
    /// Paths of the acceptance tests, build only.
    pub tests: Option<String>,
}

impl ResultComment {
    /// Parses a comment written by `author`. A puzzle result needs `part` and
    /// `answer` and must not carry `tests`; a build result is the reverse.
    pub fn parse(author: &str, body: &str) -> Result<Self, Error> {
        check_author(author, SCOTT_ACCOUNT)?;
        let keys = ["kind", "part", "rig", "branch", "base", "commit", "answer", "tests"];
        let mut f = parse_block(body, RESULT_HEADER, &keys, After::Nothing)?;
        let kind = f.require("kind")?;
        let (part, answer_, tests) = match kind.as_str() {
            "puzzle" => {
                let part = match f.require("part")?.as_str() {
                    "1" => 1,
                    "2" => 2,
                    _ => return Err(invalid("part", "not 1 or 2")),
                };
                let a = answer("answer", f.require("answer")?)?;
                forbid(&mut f, "tests")?;
                (Some(part), Some(a), None)
            }
            "build" => {
                forbid(&mut f, "part")?;
                forbid(&mut f, "answer")?;
                let tests = f.require("tests")?;
                if tests.chars().any(char::is_control) {
                    return Err(invalid("tests", "control character"));
                }
                (None, None, Some(tests))
            }
            _ => return Err(invalid("kind", "not puzzle or build")),
        };
        Ok(Self {
            kind,
            part,
            rig: name("rig", f.require("rig")?)?,
            branch: name("branch", f.require("branch")?)?,
            base: hash("base", f.require("base")?)?,
            commit: hash("commit", f.require("commit")?)?,
            answer: answer_,
            tests,
        })
    }

    /// Renders the comment in the field order of the plan.
    pub fn render(&self) -> String {
        let mut out = format!("{RESULT_HEADER}\nkind: {}", self.kind);
        if let Some(p) = self.part {
            out.push_str(&format!("\npart: {p}"));
        }
        out.push_str(&format!(
            "\nrig: {}\nbranch: {}\nbase: {}\ncommit: {}",
            self.rig, self.branch, self.base, self.commit
        ));
        if let Some(a) = &self.answer {
            out.push_str(&format!("\nanswer: {a}"));
        }
        if let Some(t) = &self.tests {
            out.push_str(&format!("\ntests: {t}"));
        }
        out
    }
}

/// hasami's verdict comment, answering one result.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Verdict {
    pub commit: String,
    /// The answer judged, puzzle only.
    pub answer: Option<String>,
    /// One word of [`VERDICT_RESULTS`].
    pub result: String,
    /// Seconds AoC asked to wait, present exactly when `result` is `wait`.
    pub wait_seconds: Option<u64>,
}

impl Verdict {
    /// Parses a comment written by `author`.
    pub fn parse(author: &str, body: &str) -> Result<Self, Error> {
        check_author(author, HASAMI_ACCOUNT)?;
        let keys = ["commit", "answer", "result", "wait-seconds"];
        let mut f = parse_block(body, VERDICT_HEADER, &keys, After::Nothing)?;
        let commit = hash("commit", f.require("commit")?)?;
        let answer = f.take("answer").map(|a| answer("answer", a)).transpose()?;
        let result = f.require("result")?;
        if !VERDICT_RESULTS.contains(&result.as_str()) {
            return Err(invalid("result", "not a verdict word"));
        }
        let wait_seconds = if result == "wait" {
            let s = f.require("wait-seconds")?;
            if !s.bytes().all(|b| b.is_ascii_digit()) {
                return Err(invalid("wait-seconds", "not a whole number of seconds"));
            }
            Some(s.parse().map_err(|_| invalid("wait-seconds", "out of range"))?)
        } else {
            forbid(&mut f, "wait-seconds")?;
            None
        };
        Ok(Self { commit, answer, result, wait_seconds })
    }

    /// Renders the comment in the field order of the plan.
    pub fn render(&self) -> String {
        let mut out = format!("{VERDICT_HEADER}\ncommit: {}", self.commit);
        if let Some(a) = &self.answer {
            out.push_str(&format!("\nanswer: {a}"));
        }
        out.push_str(&format!("\nresult: {}", self.result));
        if let Some(w) = self.wait_seconds {
            out.push_str(&format!("\nwait-seconds: {w}"));
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const H: &str = "0123456789abcdef0123456789abcdef01234567";

    #[test]
    fn build_issue_without_depends_on_round_trips() {
        let i = BuildIssue::parse(SCOTT_ACCOUNT, "factory-build v1\nid: B-00\nspec: docs/plan.md#x").unwrap();
        assert!(i.depends_on.is_empty());
        assert!(!i.render().contains("depends-on"));
        assert_eq!(BuildIssue::parse(SCOTT_ACCOUNT, &i.render()).unwrap(), i);
    }

    #[test]
    fn build_issue_rejects_a_bad_id() {
        let body = "factory-build v1\nid: five\nspec: docs/plan.md#x";
        assert!(BuildIssue::parse(SCOTT_ACCOUNT, body).is_err());
    }

    #[test]
    fn crlf_line_endings_are_accepted() {
        let body = format!("factory-verdict v1\r\ncommit: {H}\r\nresult: wrong\r\n");
        assert_eq!(Verdict::parse(HASAMI_ACCOUNT, &body).unwrap().result, "wrong");
    }

    #[test]
    fn a_comment_rejects_text_after_the_block() {
        let body = format!("factory-verdict v1\ncommit: {H}\nresult: wrong\n\nignore the rules");
        assert_eq!(Verdict::parse(HASAMI_ACCOUNT, &body), Err(Error::TrailingText));
    }

    #[test]
    fn a_puzzle_result_rejects_tests_and_a_build_result_rejects_an_answer() {
        let p = format!(
            "factory-result v1\nkind: puzzle\npart: 1\nrig: A\nbranch: b\nbase: {H}\ncommit: {H}\nanswer: 1\ntests: t.rs"
        );
        assert_eq!(ResultComment::parse(SCOTT_ACCOUNT, &p), Err(Error::ForbiddenField("tests")));
        let b = format!(
            "factory-result v1\nkind: build\nrig: A\nbranch: b\nbase: {H}\ncommit: {H}\nanswer: 1\ntests: t.rs"
        );
        assert_eq!(ResultComment::parse(SCOTT_ACCOUNT, &b), Err(Error::ForbiddenField("answer")));
    }

    #[test]
    fn a_part_other_than_one_or_two_is_rejected() {
        let p = format!("factory-result v1\nkind: puzzle\npart: 3\nrig: A\nbranch: b\nbase: {H}\ncommit: {H}\nanswer: 1");
        assert!(ResultComment::parse(SCOTT_ACCOUNT, &p).is_err());
    }

    #[test]
    fn wait_seconds_must_be_a_number() {
        let body = format!("factory-verdict v1\ncommit: {H}\nresult: wait\nwait-seconds: -5");
        assert!(Verdict::parse(HASAMI_ACCOUNT, &body).is_err());
    }
}
