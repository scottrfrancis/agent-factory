//! The issue-thread formats of docs/plan.md, "The issue thread": the build
//! issue body, the puzzle issue body, dev's result comment and hasami's
//! verdict comment.
//!
//! Each parser is a data-diode allow list: it accepts a body only from the
//! expected account, with the exact header line and version, each required
//! field once, no unknown field, and every value checked against its pattern.
//! Anything else is an error, which the pollers treat as "not for us". The
//! controller and the gate pass these values to `git` and `gh`, so no value
//! may start with `-`.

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
const PUZZLE_HEADER: &str = "factory-puzzle v1";
const RESULT_HEADER: &str = "factory-result v1";
const VERDICT_HEADER: &str = "factory-verdict v1";
/// The header of the controller's feedback comment after a rejection (B-66).
pub const FEEDBACK_HEADER: &str = "factory-feedback v1";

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

/// Yields each line of `body` (without its `\n` or `\r\n`) together with
/// everything after it, so the text after the block comes back unchanged.
fn lines_with_rest(body: &str) -> impl Iterator<Item = (&str, &str)> {
    let mut rest = body;
    std::iter::from_fn(move || {
        if rest.is_empty() {
            return None;
        }
        let (line, next) = match rest.find('\n') {
            Some(i) => (&rest[..i], &rest[i + 1..]),
            None => (rest, ""),
        };
        rest = next;
        Some((line.strip_suffix('\r').unwrap_or(line), next))
    })
}

/// Reads the header line and the `key: value` lines up to the first empty
/// line or the end. Returns the fields and everything after the empty line.
fn parse_block<'a>(
    body: &'a str,
    header: &'static str,
    keys: &[&'static str],
    after: After,
) -> Result<(Fields, &'a str), Error> {
    let mut lines = lines_with_rest(body);
    match lines.next() {
        Some((first, _)) if first == header => {}
        _ => return Err(Error::WrongHeader { expected: header }),
    }
    let mut fields = Fields(Vec::new());
    let mut text = "";
    for (line, rest) in lines.by_ref() {
        if line.is_empty() {
            text = rest;
            break;
        }
        let (key, value) = line
            .split_once(": ")
            .ok_or_else(|| Error::MalformedLine(line.to_string()))?;
        let key = keys
            .iter()
            .copied()
            .find(|k| *k == key)
            .ok_or_else(|| Error::UnknownField(key.to_string()))?;
        if fields.0.iter().any(|(k, _)| *k == key) {
            return Err(Error::DuplicateField(key.to_string()));
        }
        if value.is_empty() {
            return Err(invalid(key, "empty"));
        }
        // The one exception: a verdict may judge a negative whole-number
        // answer (a dry run compares one against its known answer), and a
        // feedback comment repeats such answers and the bounds they set. That
        // value is a sign and digits only, and nothing passes it to a command.
        let signed = match (header, key) {
            (VERDICT_HEADER, "answer") => is_negative_integer(value),
            (FEEDBACK_HEADER, "rejected" | "low" | "high" | "wrong") => value.split(", ").all(is_verdict_answer),
            _ => false,
        };
        if value.starts_with('-') && !signed {
            return Err(invalid(key, "starts with '-'"));
        }
        fields.0.push((key, value.to_string()));
    }
    if after == After::Nothing && !text.trim().is_empty() {
        return Err(Error::TrailingText);
    }
    Ok((fields, text))
}

fn invalid(field: &'static str, reason: &str) -> Error {
    Error::InvalidValue { field, reason: reason.to_string() }
}

fn check(field: &'static str, v: String, ok: fn(&str) -> bool, reason: &str) -> Result<String, Error> {
    if ok(&v) { Ok(v) } else { Err(invalid(field, reason)) }
}

fn forbid(fields: &mut Fields, key: &'static str) -> Result<(), Error> {
    match fields.take(key) {
        Some(_) => Err(Error::ForbiddenField(key)),
        None => Ok(()),
    }
}

// ---------- value patterns ----------

fn is_lower_or_digit(b: u8) -> bool {
    b.is_ascii_lowercase() || b.is_ascii_digit()
}

fn is_alnum_or_dash(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'-'
}

/// A commit hash: exactly 40 lowercase hex characters.
pub fn is_hash(s: &str) -> bool {
    s.len() == 40 && s.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

/// An answer: 1 to 64 characters drawn from ASCII letters, digits, `-` and
/// `,`, not starting with `-`.
pub fn is_answer(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= MAX_ANSWER_LEN
        && !s.starts_with('-')
        && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b',')
}

/// A negative whole number: `-` and 1 to 63 digits, 64 characters at most.
pub fn is_negative_integer(s: &str) -> bool {
    s.len() <= MAX_ANSWER_LEN
        && s.strip_prefix('-').is_some_and(|d| !d.is_empty() && d.bytes().all(|b| b.is_ascii_digit()))
}

/// An answer a verdict may judge: an [`is_answer`] answer, or a negative
/// whole number, which only a dry run's known answer can be compared with.
pub fn is_verdict_answer(s: &str) -> bool {
    is_answer(s) || is_negative_integer(s)
}

/// A rig name:`^[a-z][a-z0-9-]{0,31}$`.
pub fn is_rig_name(s: &str) -> bool {
    let b = s.as_bytes();
    (1..=32).contains(&b.len()) && b[0].is_ascii_lowercase() && b.iter().all(|&c| is_lower_or_digit(c) || c == b'-')
}

/// The prefix of a label that limits a rerun to one rig (B-56): `rig:<name>`.
pub const RIG_LABEL_PREFIX: &str = "rig:";

/// The label that limits a rerun to `rig`: `rig:<name>`.
pub fn rig_label(rig: &str) -> String {
    format!("{RIG_LABEL_PREFIX}{rig}")
}

/// The rigs an issue's `rig:<name>` labels name, in the labels' order; every
/// other label is ignored. A `rig:` label whose name fails the rig-name
/// pattern is an error, so no odd value reaches a command line.
pub fn rig_labels(labels: &[String]) -> Result<Vec<String>, Error> {
    labels
        .iter()
        .filter_map(|l| l.strip_prefix(RIG_LABEL_PREFIX))
        .map(|name| {
            if is_rig_name(name) {
                Ok(name.to_string())
            } else {
                Err(Error::InvalidValue { field: "label", reason: format!("{RIG_LABEL_PREFIX}{name:?} names no rig") })
            }
        })
        .collect()
}

/// A branch: `^(build|solve)/[A-Za-z0-9][A-Za-z0-9-]{0,62}$`.
pub fn is_branch(s: &str) -> bool {
    let Some(rest) = s.strip_prefix("build/").or_else(|| s.strip_prefix("solve/")) else {
        return false;
    };
    let b = rest.as_bytes();
    (1..=63).contains(&b.len()) && b[0].is_ascii_alphanumeric() && b.iter().all(|&c| is_alnum_or_dash(c))
}

/// An acceptance test path: `^crates/[a-z0-9-]+/tests/[A-Za-z0-9_-]+\.rs$`.
pub fn is_test_path(s: &str) -> bool {
    let Some(rest) = s.strip_prefix("crates/") else { return false };
    let Some((krate, file)) = rest.split_once("/tests/") else { return false };
    let Some(stem) = file.strip_suffix(".rs") else { return false };
    !krate.is_empty()
        && krate.bytes().all(|c| is_lower_or_digit(c) || c == b'-')
        && !stem.is_empty()
        && stem.bytes().all(|c| is_alnum_or_dash(c) || c == b'_')
}

/// A build id: `^B-[0-9]{2}$`.
pub fn is_build_id(s: &str) -> bool {
    s.len() == 4 && s.starts_with("B-") && s.bytes().skip(2).all(|b| b.is_ascii_digit())
}

/// A spec reference: `^docs/plan\.md#[a-z0-9][a-z0-9-]*$`.
pub fn is_spec(s: &str) -> bool {
    match s.strip_prefix("docs/plan.md#") {
        Some(a) => {
            !a.is_empty()
                && is_lower_or_digit(a.as_bytes()[0])
                && a.bytes().all(|c| is_lower_or_digit(c) || c == b'-')
        }
        None => false,
    }
}

/// A day: `1` to `25`, digits only, no leading zero.
fn parse_day(s: &str) -> Option<u8> {
    if !matches!(s.len(), 1 | 2) || s.starts_with('0') || !s.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let d: u8 = s.parse().ok()?;
    (1..=25).contains(&d).then_some(d)
}

/// A part: exactly `1` or `2`.
fn parse_part(s: &str) -> Option<u8> {
    match s {
        "1" => Some(1),
        "2" => Some(2),
        _ => None,
    }
}

/// An input path: `2026/day-NN/input.txt`, with NN from `01` to `25`.
pub fn is_input_path(s: &str) -> bool {
    match s.strip_prefix("2026/day-").and_then(|r| r.strip_suffix("/input.txt")) {
        Some(nn) => {
            nn.len() == 2
                && nn.bytes().all(|b| b.is_ascii_digit())
                && (1..=25).contains(&nn.parse::<u8>().unwrap_or(0))
        }
        None => false,
    }
}

/// A dry-run input path: `dryrun/YYYY/day-NN/input.txt`, with a 4-digit year
/// and NN from `01` to `25` (docs/plan.md, "Dry run").
pub fn is_dryrun_input_path(s: &str) -> bool {
    dryrun_year(s).is_some()
}

/// The year of a dry-run input path, or `None` when `s` is not one.
fn dryrun_year(s: &str) -> Option<&str> {
    let rest = s.strip_prefix("dryrun/")?;
    let (year, rest) = rest.split_once('/')?;
    if year.len() != 4 || !year.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let nn = rest.strip_prefix("day-")?.strip_suffix("/input.txt")?;
    let ok = nn.len() == 2
        && nn.bytes().all(|b| b.is_ascii_digit())
        && (1..=25).contains(&nn.parse::<u8>().unwrap_or(0));
    ok.then_some(year)
}

/// A puzzle URL for a given year: `https://adventofcode.com/YYYY/day/D`.
fn is_puzzle_url_for_year(s: &str, year: &str) -> bool {
    s.strip_prefix("https://adventofcode.com/")
        .and_then(|r| r.strip_prefix(year))
        .and_then(|r| r.strip_prefix("/day/"))
        .and_then(parse_day)
        .is_some()
}

/// A puzzle URL: `https://adventofcode.com/2026/day/D`, with D from 1 to 25.
pub fn is_puzzle_url(s: &str) -> bool {
    s.strip_prefix("https://adventofcode.com/2026/day/").and_then(parse_day).is_some()
}

fn hash(field: &'static str, v: String) -> Result<String, Error> {
    check(field, v, is_hash, "not 40 lowercase hex characters")
}

fn answer(field: &'static str, v: String) -> Result<String, Error> {
    check(field, v, is_answer, "not 1 to 64 letters, digits, '-' or ','")
}

// ---------- build issue ----------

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
    /// after a blank line. `depends-on:` lists build ids, or `none`.
    pub fn parse(author: &str, body: &str) -> Result<Self, Error> {
        check_author(author, SCOTT_ACCOUNT)?;
        let (mut f, _) = parse_block(body, BUILD_HEADER, &["id", "spec", "depends-on"], After::Prose)?;
        let id = check("id", f.require("id")?, is_build_id, "not a build id like B-05")?;
        let spec = check("spec", f.require("spec")?, is_spec, "not docs/plan.md#<section>")?;
        let list = f.require("depends-on")?;
        let depends_on = if list == "none" {
            Vec::new()
        } else {
            list.split(", ")
                .map(|d| check("depends-on", d.to_string(), is_build_id, "not build ids or none"))
                .collect::<Result<_, _>>()?
        };
        Ok(Self { id, spec, depends_on })
    }

    /// Renders the block, with `depends-on: none` when there is no dependency.
    pub fn render(&self) -> String {
        let deps = if self.depends_on.is_empty() { "none".to_string() } else { self.depends_on.join(", ") };
        format!("{BUILD_HEADER}\nid: {}\nspec: {}\ndepends-on: {deps}", self.id, self.spec)
    }
}

// ---------- puzzle issue ----------

/// The block that starts a puzzle issue's body in `agent-factory-data`,
/// followed after one blank line by the puzzle's text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PuzzleIssue {
    /// 1 to 25.
    pub day: u8,
    /// 1 or 2.
    pub part: u8,
    /// `2026/day-NN/input.txt`.
    pub input: String,
    /// `https://adventofcode.com/2026/day/D`.
    pub url: String,
    /// Everything after the block and its blank line, kept as is and never
    /// interpreted.
    pub text: String,
}

impl PuzzleIssue {
    /// Parses an issue body written by `author`, which must be hasami's account.
    /// A dry-run issue (`dry-run: yes`) parses too, and the flag is dropped;
    /// use [`PuzzleIssue::parse_marked`] to keep it.
    pub fn parse(author: &str, body: &str) -> Result<Self, Error> {
        Self::parse_marked(author, body).map(|(issue, _)| issue)
    }

    /// Parses like [`PuzzleIssue::parse`] and also returns whether the block
    /// carries `dry-run: yes`. A dry-run issue's input is
    /// `dryrun/YYYY/day-NN/input.txt` and its URL names the same year; that
    /// input is valid only with the field, and the field only with that input.
    pub fn parse_marked(author: &str, body: &str) -> Result<(Self, bool), Error> {
        check_author(author, HASAMI_ACCOUNT)?;
        let keys = ["day", "part", "input", "url", "dry-run"];
        let (mut f, text) = parse_block(body, PUZZLE_HEADER, &keys, After::Prose)?;
        let day = parse_day(&f.require("day")?).ok_or_else(|| invalid("day", "not 1 to 25"))?;
        let part = parse_part(&f.require("part")?).ok_or_else(|| invalid("part", "not 1 or 2"))?;
        let dry = match f.take("dry-run").as_deref() {
            None => false,
            Some("yes") => true,
            Some(_) => return Err(invalid("dry-run", "not yes")),
        };
        let input = f.require("input")?;
        let url = f.require("url")?;
        let (input, url) = if dry {
            let year = dryrun_year(&input)
                .ok_or_else(|| invalid("input", "not dryrun/YYYY/day-NN/input.txt"))?
                .to_string();
            if !is_puzzle_url_for_year(&url, &year) {
                return Err(invalid("url", "not an AoC day URL for the dry run's year"));
            }
            (input, url)
        } else {
            (
                check("input", input, is_input_path, "not 2026/day-NN/input.txt")?,
                check("url", url, is_puzzle_url, "not an AoC 2026 day URL")?,
            )
        };
        Ok((Self { day, part, input, url, text: text.to_string() }, dry))
    }

    /// The year of a dry-run part, read from its `dryrun/YYYY/...` input
    /// path, or `None` for a live or backfill part.
    pub fn dry_run_year(&self) -> Option<u16> {
        dryrun_year(&self.input).and_then(|y| y.parse().ok())
    }

    /// Where a rig's crate for this part lives in the data repo: a live or
    /// backfill part's under `2026/rigs/<rig>/day-NN`, and a dry run's under
    /// `dryrun/YYYY/rigs/<rig>/day-NN`, so dry-run code never mixes with the
    /// event's (docs/plan.md#controller). The controller writes it there and
    /// the gate builds it from there.
    pub fn crate_dir(&self, rig: &str) -> String {
        match self.dry_run_year() {
            Some(year) => format!("dryrun/{year}/rigs/{rig}/day-{:02}", self.day),
            None => format!("2026/rigs/{rig}/day-{:02}", self.day),
        }
    }

    /// Renders the block, one blank line and the text.
    pub fn render(&self) -> String {
        self.render_with(false)
    }

    /// Renders the block with `dry-run: yes` as its last field, one blank
    /// line and the text.
    pub fn render_dry_run(&self) -> String {
        self.render_with(true)
    }

    fn render_with(&self, dry: bool) -> String {
        let flag = if dry { "dry-run: yes\n" } else { "" };
        format!(
            "{PUZZLE_HEADER}\nday: {}\npart: {}\ninput: {}\nurl: {}\n{flag}\n{}",
            self.day, self.part, self.input, self.url, self.text
        )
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
    /// `answer` and must not carry `tests`; a build result is the reverse. A
    /// puzzle result's `rigs:` (B-66) is checked and dropped here; read it
    /// with [`AgreedResult::parse`].
    pub fn parse(author: &str, body: &str) -> Result<Self, Error> {
        AgreedResult::parse(author, body).map(|a| a.result)
    }

    fn parse_with_rigs(author: &str, body: &str) -> Result<(Self, Option<String>), Error> {
        check_author(author, SCOTT_ACCOUNT)?;
        let keys = ["kind", "part", "rig", "rigs", "branch", "base", "commit", "answer", "tests"];
        let (mut f, _) = parse_block(body, RESULT_HEADER, &keys, After::Nothing)?;
        let kind = f.require("kind")?;
        let (part, answer_, tests, rigs) = match kind.as_str() {
            "puzzle" => {
                let part = parse_part(&f.require("part")?).ok_or_else(|| invalid("part", "not 1 or 2"))?;
                let a = answer("answer", f.require("answer")?)?;
                forbid(&mut f, "tests")?;
                (Some(part), Some(a), None, f.take("rigs"))
            }
            "build" => {
                forbid(&mut f, "part")?;
                forbid(&mut f, "answer")?;
                forbid(&mut f, "rigs")?;
                let tests = f.require("tests")?;
                if !tests.split(", ").all(is_test_path) {
                    return Err(invalid("tests", "not paths like crates/<crate>/tests/<name>.rs"));
                }
                (None, None, Some(tests), None)
            }
            _ => return Err(invalid("kind", "not puzzle or build")),
        };
        let result = Self {
            kind,
            part,
            rig: check("rig", f.require("rig")?, is_rig_name, "not a rig name")?,
            branch: check("branch", f.require("branch")?, is_branch, "not a build/ or solve/ branch")?,
            base: hash("base", f.require("base")?)?,
            commit: hash("commit", f.require("commit")?)?,
            answer: answer_,
            tests,
        };
        Ok((result, rigs))
    }

    /// Renders the comment in the field order of the plan.
    pub fn render(&self) -> String {
        self.render_naming(None)
    }

    /// Renders the comment with `rigs:` after `rig:` when `rigs` is given.
    fn render_naming(&self, rigs: Option<&[String]>) -> String {
        let mut out = format!("{RESULT_HEADER}\nkind: {}", self.kind);
        if let Some(p) = self.part {
            out.push_str(&format!("\npart: {p}"));
        }
        out.push_str(&format!("\nrig: {}", self.rig));
        if let Some(rigs) = rigs {
            out.push_str(&format!("\nrigs: {}", rigs.join(", ")));
        }
        out.push_str(&format!("\nbranch: {}\nbase: {}\ncommit: {}", self.branch, self.base, self.commit));
        if let Some(a) = &self.answer {
            out.push_str(&format!("\nanswer: {a}"));
        }
        if let Some(t) = &self.tests {
            out.push_str(&format!("\ntests: {t}"));
        }
        out
    }
}

/// A rig-name list as a comment writes it: names joined by `, `, each a
/// rig name and each once.
fn rig_list(field: &'static str, v: &str) -> Result<Vec<String>, Error> {
    let names: Vec<String> = v.split(", ").map(str::to_string).collect();
    if !names.iter().all(|n| is_rig_name(n)) {
        return Err(invalid(field, "not rig names joined by ', '"));
    }
    if names.iter().enumerate().any(|(i, n)| names[..i].contains(n)) {
        return Err(invalid(field, "names a rig twice"));
    }
    Ok(names)
}

/// A puzzle result together with the lines that printed its answer (B-66):
/// the optional `rigs:` field after `rig:`, rig names joined by `, `, each
/// once and `rig:` among them. `rig:` is the line whose branch and commit
/// the comment names. A result without `rigs:` names its one line `rig:`.
/// The parser is the same data-diode allow list as [`ResultComment`]'s, so a
/// `rigs:` that breaks these rules makes the comment no result at all.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AgreedResult {
    pub result: ResultComment,
    /// The lines `rigs:` names, in its order, or `None` without the field.
    pub rigs: Option<Vec<String>>,
}

impl AgreedResult {
    /// Parses a result comment written by `author`, with its `rigs:`.
    pub fn parse(author: &str, body: &str) -> Result<Self, Error> {
        let (result, rigs) = ResultComment::parse_with_rigs(author, body)?;
        let rigs = rigs.map(|v| rig_list("rigs", &v)).transpose()?;
        if rigs.as_ref().is_some_and(|r| !r.contains(&result.rig)) {
            return Err(invalid("rigs", "does not name rig"));
        }
        Ok(Self { result, rigs })
    }

    /// The lines that printed the answer: `rigs:`, or `rig:` alone.
    pub fn lines(&self) -> Vec<String> {
        self.rigs.clone().unwrap_or_else(|| vec![self.result.rig.clone()])
    }

    /// Renders the comment, with `rigs:` after `rig:` when it names lines.
    pub fn render(&self) -> String {
        self.result.render_naming(self.rigs.as_deref())
    }
}

/// The controller's feedback comment after AoC rejects an answer (B-66): the
/// traveler's record of the nonconformance, from which every later seat's
/// `{feedback}` is rendered. The fields come once each, in this order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Feedback {
    /// The number of the rejection on the part, 1 for the first.
    pub round: u32,
    /// The rejected answer.
    pub rejected: String,
    /// AoC's word for it: `too-high`, `too-low` or `wrong`.
    pub result: String,
    /// The largest answer AoC called too low after the rejection, if any.
    pub low: Option<String>,
    /// The smallest answer AoC called too high after the rejection, if any.
    pub high: Option<String>,
    /// The answers AoC called wrong with no direction.
    pub wrong: Vec<String>,
    /// The lines that printed the rejected answer.
    pub lines: Vec<String>,
    /// When the controller wrote it, UTC, `YYYY-MM-DDTHH:MM:SSZ`.
    pub time: String,
}

/// The words a rejection's verdict may carry.
pub const REJECTION_RESULTS: &[&str] = &["too-high", "too-low", "wrong"];

/// A UTC time as `YYYY-MM-DDTHH:MM:SSZ`.
pub fn is_utc_second(s: &str) -> bool {
    let b = s.as_bytes();
    b.len() == 20
        && b.iter().enumerate().all(|(i, c)| match i {
            4 | 7 => *c == b'-',
            10 => *c == b'T',
            13 | 16 => *c == b':',
            19 => *c == b'Z',
            _ => c.is_ascii_digit(),
        })
}

impl Feedback {
    /// Parses a comment written by `author`, which must be Scott's account.
    pub fn parse(author: &str, body: &str) -> Result<Self, Error> {
        check_author(author, SCOTT_ACCOUNT)?;
        let keys = ["round", "rejected", "result", "low", "high", "wrong", "lines", "time"];
        let (mut f, _) = parse_block(body, FEEDBACK_HEADER, &keys, After::Nothing)?;
        let round = f.require("round")?;
        let round: u32 = (!round.starts_with('0') && round.bytes().all(|b| b.is_ascii_digit()))
            .then(|| round.parse().ok())
            .flatten()
            .ok_or_else(|| invalid("round", "not a whole number from 1"))?;
        let rejected = check("rejected", f.require("rejected")?, is_verdict_answer, "not an answer")?;
        let result = check("result", f.require("result")?, |r| REJECTION_RESULTS.contains(&r), "not a rejection")?;
        let optional = |field: &'static str, v: String| -> Result<Option<String>, Error> {
            if v == "none" { Ok(None) } else { check(field, v, is_verdict_answer, "not an answer or none").map(Some) }
        };
        let low = optional("low", f.require("low")?)?;
        let high = optional("high", f.require("high")?)?;
        let wrong = f.require("wrong")?;
        let wrong = if wrong == "none" {
            Vec::new()
        } else {
            let list: Vec<String> = wrong.split(", ").map(str::to_string).collect();
            if !list.iter().all(|a| is_verdict_answer(a)) {
                return Err(invalid("wrong", "not answers joined by ', ' or none"));
            }
            list
        };
        let lines = rig_list("lines", &f.require("lines")?)?;
        let time = check("time", f.require("time")?, is_utc_second, "not YYYY-MM-DDTHH:MM:SSZ")?;
        Ok(Self { round, rejected, result, low, high, wrong, lines, time })
    }

    /// Renders the block: every field once, in order, `none` for an empty one.
    pub fn render(&self) -> String {
        let or_none = |v: &Option<String>| v.clone().unwrap_or_else(|| "none".into());
        let wrong = if self.wrong.is_empty() { "none".to_string() } else { self.wrong.join(", ") };
        format!(
            "{FEEDBACK_HEADER}\nround: {}\nrejected: {}\nresult: {}\nlow: {}\nhigh: {}\nwrong: {wrong}\nlines: {}\ntime: {}",
            self.round,
            self.rejected,
            self.result,
            or_none(&self.low),
            or_none(&self.high),
            self.lines.join(", "),
            self.time
        )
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
        let (mut f, _) = parse_block(body, VERDICT_HEADER, &keys, After::Nothing)?;
        let commit = hash("commit", f.require("commit")?)?;
        let answer = f
            .take("answer")
            .map(|a| check("answer", a, is_verdict_answer, "not an answer or a negative whole number"))
            .transpose()?;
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

    fn labels(v: &[&str]) -> Vec<String> {
        v.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn a_rig_label_is_the_prefix_and_the_name() {
        assert_eq!(rig_label("rig-g"), "rig:rig-g");
    }

    #[test]
    fn rig_labels_name_their_rigs_in_the_labels_order_and_other_labels_are_ignored() {
        let l = labels(&["puzzle", "rig:rig-c", "day-03", "rerun", "rig:rig-a", "rigs:rig-b", "brig:rig-d", "part-1"]);
        assert_eq!(rig_labels(&l).unwrap(), ["rig-c", "rig-a"]);
        assert!(rig_labels(&labels(&["puzzle", "day-03", "part-1", "rerun"])).unwrap().is_empty());
        assert!(rig_labels(&[]).unwrap().is_empty());
    }

    #[test]
    fn a_rig_label_whose_name_fails_the_pattern_is_an_error() {
        for bad in ["rig:", "rig:RIG-A", "rig:-x", "rig:rig a", "rig:rig-a\n"] {
            assert!(rig_labels(&labels(&["puzzle", "rig:rig-a", bad])).is_err(), "{bad:?}");
        }
    }

    #[test]
    fn a_live_parts_crate_lives_under_2026_rigs_and_a_dry_runs_under_dryrun() {
        let live = PuzzleIssue {
            day: 5,
            part: 2,
            input: "2026/day-05/input.txt".into(),
            url: "https://adventofcode.com/2026/day/5".into(),
            text: String::new(),
        };
        assert_eq!(live.crate_dir("rig-a"), "2026/rigs/rig-a/day-05");
        let dry = PuzzleIssue { input: "dryrun/2023/day-05/input.txt".into(), ..live };
        assert_eq!(dry.crate_dir("rig-b"), "dryrun/2023/rigs/rig-b/day-05");
        assert_eq!(dry.dry_run_year(), Some(2023));
    }

    #[test]
    fn build_issue_with_depends_on_none_round_trips() {
        let i = BuildIssue::parse(SCOTT_ACCOUNT, "factory-build v1\nid: B-00\nspec: docs/plan.md#x\ndepends-on: none").unwrap();
        assert!(i.depends_on.is_empty());
        assert!(i.render().ends_with("\ndepends-on: none"));
        assert_eq!(BuildIssue::parse(SCOTT_ACCOUNT, &i.render()).unwrap(), i);
    }

    #[test]
    fn build_issue_requires_depends_on() {
        let body = "factory-build v1\nid: B-00\nspec: docs/plan.md#x";
        assert_eq!(BuildIssue::parse(SCOTT_ACCOUNT, body), Err(Error::MissingField("depends-on")));
    }

    #[test]
    fn puzzle_issue_keeps_crlf_text_unchanged() {
        let body = "factory-puzzle v1\r\nday: 1\r\npart: 2\r\ninput: 2026/day-01/input.txt\r\nurl: https://adventofcode.com/2026/day/1\r\n\r\nline\r\n";
        let i = PuzzleIssue::parse(HASAMI_ACCOUNT, body).unwrap();
        assert_eq!((i.day, i.part), (1, 2));
        assert_eq!(i.text, "line\r\n");
    }

    #[test]
    fn puzzle_issue_rejects_a_day_outside_the_url_pattern() {
        let body = "factory-puzzle v1\nday: 1\npart: 1\ninput: 2026/day-01/input.txt\nurl: https://adventofcode.com/2026/day/26";
        assert!(PuzzleIssue::parse(HASAMI_ACCOUNT, body).is_err());
    }

    #[test]
    fn several_test_paths_are_a_comma_list() {
        let ok = format!(
            "factory-result v1\nkind: build\nrig: rig-a\nbranch: build/b-01\nbase: {H}\ncommit: {H}\ntests: crates/a/tests/x.rs, crates/b/tests/y.rs"
        );
        assert!(ResultComment::parse(SCOTT_ACCOUNT, &ok).is_ok());
        assert!(ResultComment::parse(SCOTT_ACCOUNT, &ok.replace(", ", ",")).is_err());
    }

    #[test]
    fn an_answer_may_not_start_with_a_dash() {
        assert!(is_answer("1-2"));
        assert!(!is_answer("-12"));
    }
    #[test]
    fn only_a_verdict_carries_a_negative_whole_number() {
        assert!(is_verdict_answer("-12") && is_verdict_answer("12"));
        assert!(!is_verdict_answer("-") && !is_verdict_answer("-1a") && !is_verdict_answer("--1"));
        let v = format!("factory-verdict v1\ncommit: {H}\nanswer: -12\nresult: too-low");
        assert_eq!(Verdict::parse(HASAMI_ACCOUNT, &v).unwrap().answer.as_deref(), Some("-12"));
        let r = format!("factory-result v1\nkind: puzzle\npart: 1\nrig: rig-a\nbranch: solve/b\nbase: {H}\ncommit: {H}\nanswer: -12");
        assert!(ResultComment::parse(SCOTT_ACCOUNT, &r).is_err());
        assert!(Verdict::parse(HASAMI_ACCOUNT, &v.replace("answer: -12", "answer: -1x")).is_err());
    }

    #[test]
    fn a_dry_run_url_must_name_the_input_year() {
        let body = "factory-puzzle v1\nday: 5\npart: 1\ninput: dryrun/2023/day-05/input.txt\nurl: https://adventofcode.com/2024/day/5\ndry-run: yes\n\nT\n";
        assert!(PuzzleIssue::parse_marked(HASAMI_ACCOUNT, body).is_err());
        assert!(PuzzleIssue::parse_marked(HASAMI_ACCOUNT, &body.replace("2024/day", "2023/day")).is_ok());
    }

    #[test]
    fn build_issue_rejects_a_bad_id() {
        let body = "factory-build v1\nid: five\nspec: docs/plan.md#x\ndepends-on: none";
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
            "factory-result v1\nkind: puzzle\npart: 1\nrig: rig-a\nbranch: solve/b\nbase: {H}\ncommit: {H}\nanswer: 1\ntests: crates/a/tests/t.rs"
        );
        assert_eq!(ResultComment::parse(SCOTT_ACCOUNT, &p), Err(Error::ForbiddenField("tests")));
        let b = format!(
            "factory-result v1\nkind: build\nrig: rig-a\nbranch: solve/b\nbase: {H}\ncommit: {H}\nanswer: 1\ntests: crates/a/tests/t.rs"
        );
        assert_eq!(ResultComment::parse(SCOTT_ACCOUNT, &b), Err(Error::ForbiddenField("answer")));
    }

    #[test]
    fn a_part_other_than_one_or_two_is_rejected() {
        let p = format!("factory-result v1\nkind: puzzle\npart: 3\nrig: rig-a\nbranch: solve/b\nbase: {H}\ncommit: {H}\nanswer: 1");
        assert!(ResultComment::parse(SCOTT_ACCOUNT, &p).is_err());
    }

    fn agreed(rigs: Option<&str>) -> String {
        let rigs = rigs.map_or(String::new(), |r| format!("rigs: {r}\n"));
        format!("factory-result v1\nkind: puzzle\npart: 1\nrig: rig-a\n{rigs}branch: solve/b\nbase: {H}\ncommit: {H}\nanswer: 42")
    }

    #[test]
    fn a_result_names_its_lines_with_rigs_and_without_it_names_rig_alone() {
        let a = AgreedResult::parse(SCOTT_ACCOUNT, &agreed(Some("rig-a, rig-b"))).unwrap();
        assert_eq!(a.rigs.as_deref(), Some(&["rig-a".to_string(), "rig-b".to_string()][..]));
        assert_eq!(a.lines(), ["rig-a", "rig-b"]);
        assert_eq!(a.result.rig, "rig-a");
        assert_eq!(a.render(), agreed(Some("rig-a, rig-b")), "rigs: follows rig:");
        assert_eq!(ResultComment::parse(SCOTT_ACCOUNT, &a.render()).unwrap(), a.result, "the old parser reads it too");
        let old = AgreedResult::parse(SCOTT_ACCOUNT, &agreed(None)).unwrap();
        assert_eq!((old.rigs.clone(), old.lines()), (None, vec!["rig-a".to_string()]));
        let lone = AgreedResult { result: a.result.clone(), rigs: None };
        assert_eq!(lone.render(), a.result.render());
    }

    #[test]
    fn a_rigs_field_that_breaks_its_rules_is_no_result() {
        for bad in ["rig-b, rig-c", "rig-a, rig-a", "rig-a,rig-b", "rig-a rig-b", "rig-a, ", "rig-a, RIG-B", "rig-a, -x"] {
            assert!(AgreedResult::parse(SCOTT_ACCOUNT, &agreed(Some(bad))).is_err(), "{bad:?}");
            assert!(ResultComment::parse(SCOTT_ACCOUNT, &agreed(Some(bad))).is_err(), "{bad:?}");
        }
        assert!(AgreedResult::parse(SCOTT_ACCOUNT, &agreed(Some("rig-a"))).is_ok());
        let build = format!(
            "factory-result v1\nkind: build\nrig: rig-a\nrigs: rig-a\nbranch: build/b-01\nbase: {H}\ncommit: {H}\ntests: crates/a/tests/x.rs"
        );
        assert_eq!(AgreedResult::parse(SCOTT_ACCOUNT, &build), Err(Error::ForbiddenField("rigs")));
    }

    fn feedback() -> Feedback {
        Feedback {
            round: 2,
            rejected: "30".into(),
            result: "too-low".into(),
            low: Some("30".into()),
            high: Some("42".into()),
            wrong: vec!["abc".into(), "7".into()],
            lines: vec!["rig-a".into(), "rig-b".into()],
            time: "2026-12-07T05:00:00Z".into(),
        }
    }

    #[test]
    fn a_feedback_comment_renders_every_field_once_in_order_and_round_trips() {
        let f = feedback();
        assert_eq!(
            f.render(),
            "factory-feedback v1\nround: 2\nrejected: 30\nresult: too-low\nlow: 30\nhigh: 42\nwrong: abc, 7\nlines: rig-a, rig-b\ntime: 2026-12-07T05:00:00Z"
        );
        assert_eq!(Feedback::parse(SCOTT_ACCOUNT, &f.render()).unwrap(), f);
        let none = Feedback { low: None, high: None, wrong: vec![], ..f.clone() };
        assert!(none.render().contains("\nlow: none\nhigh: none\nwrong: none\n"), "{}", none.render());
        assert_eq!(Feedback::parse(SCOTT_ACCOUNT, &none.render()).unwrap(), none);
        let negative = Feedback { rejected: "-5".into(), low: Some("-5".into()), ..f.clone() };
        assert_eq!(Feedback::parse(SCOTT_ACCOUNT, &negative.render()).unwrap(), negative);
    }

    #[test]
    fn a_feedback_comment_from_another_account_or_with_a_bad_field_is_rejected() {
        let good = feedback().render();
        assert!(Feedback::parse(HASAMI_ACCOUNT, &good).is_err());
        for (from, to) in [
            ("round: 2", "round: 0"),
            ("round: 2", "round: x"),
            ("result: too-low", "result: accepted"),
            ("lines: rig-a, rig-b", "lines: rig-a,rig-b"),
            ("lines: rig-a, rig-b", "lines: rig-a, rig-a"),
            ("time: 2026-12-07T05:00:00Z", "time: 2026-12-07 05:00:00"),
            ("high: 42", "high: 4 2"),
            ("low: 30", "low: -"),
        ] {
            assert!(Feedback::parse(SCOTT_ACCOUNT, &good.replace(from, to)).is_err(), "{to:?}");
        }
        assert!(Feedback::parse(SCOTT_ACCOUNT, &format!("{good}\n\nmore")).is_err());
        assert!(Feedback::parse(SCOTT_ACCOUNT, &good.replace("\ntime: 2026-12-07T05:00:00Z", "")).is_err());
    }

    #[test]
    fn wait_seconds_must_be_a_number() {
        let body = format!("factory-verdict v1\ncommit: {H}\nresult: wait\nwait-seconds: -5");
        assert!(Verdict::parse(HASAMI_ACCOUNT, &body).is_err());
    }
}
