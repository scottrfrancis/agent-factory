//! Redaction of the markdown a day publishes (B-67, ADR-0016): each line's
//! design files and the book chapter. In data-diode terms (the data-diode
//! list control pattern) this is the scrub step in front of the hard gate:
//! [`Redactor::redact`] replaces, line by line, what the black list names
//! with a marker, and [`Redactor::find`] runs the same rules over the result
//! as the gate, so anything a rule still finds fails the publication. Every
//! function here is pure: it reads no file and writes none.
//!
//! The rules, and the marker each writes:
//!
//! * an answer, as a whole word: each accepted answer and each answer in the
//!   day's records of three characters or more, `[answer]`, inside its line;
//! * a run of two or more consecutive lines holding consecutive lines of one
//!   of the puzzle's example blocks, eight characters or more of them
//!   together, `[puzzle example removed]`, one line for the run;
//! * a line holding 24 consecutive characters of an input line, or inside a
//!   run of three lines holding three consecutive non-blank input lines,
//!   `[input removed]`, one line for each;
//! * a line holding twelve consecutive words of the puzzle's prose, the text
//!   of the pages' `<article>` elements outside `<pre>`, compared in lower
//!   case on letters, digits and apostrophes, `[puzzle text removed]`.
//!
//! A line holds another, as in B-62's check of the code, when it contains it
//! once both are trimmed, so a quoted, indented or bulleted copy counts. A
//! blank line of an example block matches only a blank line, and a run
//! neither starts nor ends on one. Example runs that touch become one marker.
//! A line that several line rules find takes the first marker of example,
//! input and prose, and answers are replaced only in the lines those rules
//! leave. B-62's check of a whole example block is the example rule applied
//! to the whole block, so the gate repeats it, except for a block of under
//! eight characters, which the rule lets through.
//!
//! The rows of `records.jsonl` take the answer rule alone (B-97), from the
//! [`RecordRedactor`]: in every string value of a row, at any depth, each
//! accepted answer becomes `[answer]` wherever it stands, inside a longer
//! word or number too, and then each answer in the day's records of three
//! characters or more as a whole word. Keys and numbers are left as they
//! are, and the gate in front of the records is B-67's check that no
//! accepted answer is left anywhere in them.
//!
//! Since B-77, a line that holds the two characters `\n` is also read as the
//! pieces it splits into at each such escape, each trimmed, by
//! [`escaped_run`], so an example or input written in one string is found.
//! Pieces holding an example run, by the example rule above, or three
//! consecutive non-blank input lines make the whole line
//! `[puzzle example removed]` or `[input removed]`, in the same order of
//! markers, and an example line found this way joins the example runs it
//! touches. The scrub and the gate read every line through the same rules,
//! and the black list's check of code reads it through [`escaped_run`] too.
//! A line with no `\n` is one piece, and the pieces add nothing to it.
//!
//! Since B-104, a puzzle value quoted inline is replaced too. The values are
//! read from the pages by [`puzzle_values`]: inside each `<article>`, the
//! text of every `<code>` and `<em>` element, example blocks included, and
//! within it each number of three digits or more without its sign, so that a
//! page's `-905` also catches `905`, each run of numbers joined by commas,
//! and the whole text when it holds a digit or is made only of [`SYMBOLS`],
//! two different ones at least, and is three characters or longer. In each
//! line the line rules leave, after its answers, each value that stands with
//! no ASCII digit on either side, inside a word too, becomes
//! `[puzzle example removed]`, the longest first, and a code span whose whole
//! text is a value becomes the marker without its backticks. A number or a
//! run of numbers that a chapter cites a source by is left: a line or the
//! end of a range after `<name>.<ext>:`, as in `PLAN.md:120-125`, and a
//! transcript turn standing alone, as in `T123`. The marker itself holds no
//! digit and no symbol but `v`, so no value can match it. These markers are
//! counted apart, as [`Counts::inline`], and the gate reads each line the
//! same way and finds a value left as [`Marker::Example`]. No line is added
//! or removed.

use std::collections::HashSet;

use serde_json::Value;

use crate::blacklist::{decode, example_blocks, strip_tags};

/// What redaction writes in place of what it removes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Marker {
    Answer,
    Example,
    Input,
    Prose,
}

impl Marker {
    /// Every marker, in the order the scoreboard counts them.
    pub const ALL: [Marker; 4] = [Marker::Answer, Marker::Example, Marker::Input, Marker::Prose];

    /// The marker's text.
    pub fn text(self) -> &'static str {
        match self {
            Marker::Answer => "[answer]",
            Marker::Example => "[puzzle example removed]",
            Marker::Input => "[input removed]",
            Marker::Prose => "[puzzle text removed]",
        }
    }
}

/// How many of each marker a redaction wrote, and apart from them how many
/// puzzle values quoted inline it replaced (B-104).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Counts {
    markers: [u32; 4],
    inline: u32,
}

impl Counts {
    /// The number of `marker`s written by the line and answer rules. The
    /// markers written for inline values are not among them.
    pub fn get(&self, marker: Marker) -> u32 {
        self.markers[marker as usize]
    }

    /// The number of puzzle values quoted inline that were replaced by
    /// `[puzzle example removed]`.
    pub fn inline(&self) -> u32 {
        self.inline
    }

    fn add(&mut self, marker: Marker, n: u32) {
        self.markers[marker as usize] += n;
    }
}

impl std::ops::AddAssign for Counts {
    fn add_assign(&mut self, other: Counts) {
        for m in Marker::ALL {
            self.add(m, other.get(m));
        }
        self.inline += other.inline;
    }
}

/// The shortest answer redaction can tell from other text.
pub const MIN_ANSWER: usize = 3;

/// True when `answer` is long enough, [`MIN_ANSWER`] characters, for
/// redaction to tell it from other text.
pub fn redactable(answer: &str) -> bool {
    answer.chars().count() >= MIN_ANSWER
}
/// The fewest characters an example run holds.
const EXAMPLE_CHARS: usize = 8;
/// The characters of an input line that make a line input.
const INPUT_CHARS: usize = 24;
/// The consecutive input lines that make a run.
const INPUT_RUN: usize = 3;
/// The consecutive words of prose that make a line prose.
const PROSE_WORDS: usize = 12;
/// The characters a value without a digit is made of (B-104).
const SYMBOLS: &str = "#.,|<>^v@-";
/// The fewest digits of a number that is a value, and the fewest
/// characters of an element's whole text that is one.
const VALUE_CHARS: usize = 3;
/// The most characters of a file's extension in a line reference.
const EXT_CHARS: usize = 5;

/// The day's rules, built once from the answers and the cached puzzle.
#[derive(Debug, Clone, Default)]
pub struct Redactor {
    /// Answers of [`MIN_ANSWER`] characters or more, longest first.
    answers: Vec<String>,
    examples: Vec<Vec<String>>,
    /// The input's lines, trimmed, blank ones kept so no run spans them.
    input: Vec<String>,
    /// Every [`INPUT_CHARS`] consecutive characters of an input line.
    input_spans: HashSet<String>,
    /// Every [`PROSE_WORDS`] consecutive words of the prose, joined by spaces.
    prose: HashSet<String>,
    /// The puzzle values quoted inline, longest first (B-104).
    values: Vec<String>,
}

impl Redactor {
    /// The rules for `answers`, the puzzle `pages` and the `input`.
    pub fn new(answers: &[String], pages: &[&str], input: &str) -> Redactor {
        let answers = longest_first(answers, redactable);
        let input: Vec<String> = input.lines().map(|l| l.trim().to_string()).collect();
        let input_spans = input.iter().flat_map(|l| spans(l, INPUT_CHARS)).map(String::from).collect();
        let prose = pages
            .iter()
            .flat_map(|p| articles(p))
            .flat_map(|text| words(&text).windows(PROSE_WORDS).map(|w| w.join(" ")).collect::<Vec<_>>())
            .collect();
        let values: Vec<String> = pages.iter().flat_map(|p| puzzle_values(p)).collect();
        Redactor {
            answers,
            examples: pages.iter().flat_map(|p| example_blocks(p)).collect(),
            input,
            input_spans,
            prose,
            values: longest_first(&values, |v| !v.is_empty()),
        }
    }

    /// `text` with every rule's finds replaced by markers, and how many
    /// markers of each kind it wrote. Line terminators are kept, so a text
    /// no rule finds anything in comes back byte for byte.
    pub fn redact(&self, text: &str) -> (String, Counts) {
        let lines: Vec<&str> = text.split_inclusive('\n').collect();
        let bodies: Vec<&str> = lines.iter().map(|l| body(l)).collect();
        let marks = self.line_marks(&bodies);
        let mut out = String::with_capacity(text.len());
        let mut counts = Counts::default();
        let mut i = 0;
        while i < lines.len() {
            // A run of example lines ends at its last line's terminator.
            let mut next = i + 1;
            if marks[i] == Some(Marker::Example) {
                while marks.get(next) == Some(&Some(Marker::Example)) {
                    next += 1;
                }
            }
            match marks[i] {
                Some(m) => {
                    out.push_str(m.text());
                    counts.add(m, 1);
                }
                None => {
                    let (line, n) = replace_answers(bodies[i], &self.answers, Bound::Word);
                    let (line, inline) = replace_values(&line, &self.values);
                    out.push_str(&line);
                    counts.add(Marker::Answer, n);
                    counts.inline += inline;
                }
            }
            let last = lines[next - 1];
            out.push_str(&last[body(last).len()..]);
            i = next;
        }
        (out, counts)
    }

    /// The first rule that finds anything in `text`, answers first and
    /// inline values last, as [`Marker::Example`]: the gate a redacted text
    /// must pass.
    pub fn find(&self, text: &str) -> Option<Marker> {
        let lines: Vec<&str> = text.lines().collect();
        if lines.iter().any(|l| replace_answers(l, &self.answers, Bound::Word).1 > 0) {
            return Some(Marker::Answer);
        }
        let inline = || lines.iter().any(|l| replace_values_once(l, &self.values).1 > 0);
        self.line_marks(&lines).into_iter().flatten().next().or_else(|| inline().then_some(Marker::Example))
    }

    /// The marker each line takes from the line rules, if any: the first
    /// marker that a rule finds in the lines, or that [`escaped_run`] finds
    /// in the line's pieces.
    fn line_marks(&self, lines: &[&str]) -> Vec<Option<Marker>> {
        let lines: Vec<&str> = lines.iter().map(|l| l.trim()).collect();
        let rules = [
            (example_lines(&lines, &self.examples), Marker::Example),
            (input_lines(&lines, &self.input, &self.input_spans), Marker::Input),
            (prose_lines(&lines, &self.prose), Marker::Prose),
        ];
        (0..lines.len())
            .map(|i| {
                let escaped = escaped_run(lines[i], &self.examples, &self.input);
                rules.iter().find_map(|(hits, m)| (hits[i] || escaped == Some(*m)).then_some(*m))
            })
            .collect()
    }
}

/// The answer rules for the rows of `records.jsonl` (B-97), built once
/// from the day's answers. A row is JSON, and only its string values are
/// redacted; its keys and numbers are left for the gate to find.
#[derive(Debug, Clone)]
pub(crate) struct RecordRedactor {
    /// The accepted answers, replaced anywhere, longest first.
    accepted: Vec<String>,
    /// The records' answers of [`MIN_ANSWER`] characters or more, replaced
    /// as whole words, longest first.
    answers: Vec<String>,
}

impl RecordRedactor {
    /// The rules for the day's `accepted` answers and the `answers` in its
    /// records.
    pub(crate) fn new(accepted: &[String], answers: &[String]) -> RecordRedactor {
        RecordRedactor {
            accepted: longest_first(accepted, |a| !a.is_empty()),
            answers: longest_first(answers, redactable),
        }
    }

    /// Replaces the answers in every string of `value`, at any depth, with
    /// `[answer]`: each accepted answer wherever it stands, then each of the
    /// records' answers as a whole word. Returns the number replaced.
    pub(crate) fn redact(&self, value: &mut Value) -> u32 {
        match value {
            Value::String(text) => {
                let (anywhere, n) = replace_answers(text, &self.accepted, Bound::Anywhere);
                let (words, m) = replace_answers(&anywhere, &self.answers, Bound::Word);
                *text = words;
                n + m
            }
            Value::Array(items) => items.iter_mut().map(|v| self.redact(v)).sum(),
            Value::Object(members) => members.values_mut().map(|v| self.redact(v)).sum(),
            Value::Null | Value::Bool(_) | Value::Number(_) => 0,
        }
    }
}

/// `answers` trimmed, the ones `keep` takes, longest first and each once.
fn longest_first(answers: &[String], keep: fn(&str) -> bool) -> Vec<String> {
    let mut out: Vec<String> = answers.iter().map(|a| a.trim().to_string()).filter(|a| keep(a)).collect();
    out.sort_by(|a, b| b.len().cmp(&a.len()).then_with(|| a.cmp(b)));
    out.dedup();
    out
}

/// The run `line` holds when it is read as the pieces it splits into at
/// each `\n` escape, the two characters backslash and n, each piece trimmed
/// and compared as a text line is: [`Marker::Example`] for an example run
/// in the pieces, as [`example_lines`] finds one, else [`Marker::Input`] for
/// [`INPUT_RUN`] consecutive pieces holding consecutive non-blank lines of
/// `input`. A line with no escape is one piece and holds no run. The
/// redactor's scrub and gate and the black list's check of code all read a
/// line through this one function.
pub(crate) fn escaped_run(line: &str, examples: &[Vec<String>], input: &[String]) -> Option<Marker> {
    let pieces: Vec<&str> = line.split("\\n").map(str::trim).collect();
    if example_lines(&pieces, examples).contains(&true) {
        return Some(Marker::Example);
    }
    input_run_lines(&pieces, input).contains(&true).then_some(Marker::Input)
}

/// A line without its terminator, `\n` or `\r\n`.
fn body(line: &str) -> &str {
    line.strip_suffix('\n').map_or(line, |l| l.strip_suffix('\r').unwrap_or(l))
}

fn is_word(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

/// Where an answer must stand for [`replace_answers`] to replace it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Bound {
    /// As a whole word: an answer's edge that is a word character needs a
    /// character that is not one beside it.
    Word,
    /// Anywhere, inside a longer word or number too.
    Anywhere,
}

/// `line` with each of `answers` that stands where `bound` asks replaced by
/// `[answer]`, the longest first, and the number replaced. `answers` is
/// sorted longest first and holds no empty answer.
fn replace_answers(line: &str, answers: &[String], bound: Bound) -> (String, u32) {
    let mut out = String::with_capacity(line.len());
    let mut n = 0;
    let mut prev: Option<char> = None;
    let mut rest = line;
    while let Some(c) = rest.chars().next() {
        let fits = |a: &&String| {
            let edge = |x: Option<char>, y: Option<char>| !(x.is_some_and(is_word) && y.is_some_and(is_word));
            rest.starts_with(a.as_str())
                && (bound == Bound::Anywhere
                    || (edge(prev, a.chars().next()) && edge(a.chars().next_back(), rest[a.len()..].chars().next())))
        };
        match answers.iter().find(fits) {
            Some(a) => {
                out.push_str(Marker::Answer.text());
                n += 1;
                prev = a.chars().next_back();
                rest = &rest[a.len()..];
            }
            None => {
                out.push(c);
                prev = Some(c);
                rest = &rest[c.len_utf8()..];
            }
        }
    }
    (out, n)
}

/// `line` with each of `values` that stands with no ASCII digit on either
/// side replaced by `[puzzle example removed]`, and the number replaced.
/// Replacing one value can free another, as `#.|` in `#.|123` once `123` is
/// gone, so the line is read again until no value is left free. Each pass
/// takes away a digit or a symbol other than `v` that no marker puts back,
/// so the passes end. `values` is sorted longest first.
fn replace_values(line: &str, values: &[String]) -> (String, u32) {
    let mut line = line.to_string();
    let mut total = 0;
    loop {
        let (next, n) = replace_values_once(&line, values);
        if n == 0 {
            return (line, total);
        }
        line = next;
        total += n;
    }
}

/// One pass of [`replace_values`] from the left: at each place, the longest
/// of `values` with no ASCII digit before it, in the text written so far,
/// and none after it, that is not a number [`cited`] there. A value that is
/// the whole text of a code span, between an opening backtick and the next,
/// takes the backticks with it.
fn replace_values_once(line: &str, values: &[String]) -> (String, u32) {
    let mut out = String::with_capacity(line.len());
    let mut n = 0;
    let mut rest = line;
    while let Some(c) = rest.chars().next() {
        let after = |v: &String| rest[v.len()..].chars().next();
        let free = |v: &&String| {
            rest.starts_with(v.as_str())
                && !out.chars().next_back().is_some_and(|p| p.is_ascii_digit())
                && !after(v).is_some_and(|a| a.is_ascii_digit())
                && !cited(&out, v, after(v))
        };
        match values.iter().find(free) {
            Some(v) => {
                rest = &rest[v.len()..];
                let opened = out.ends_with('`') && out.matches('`').count() % 2 == 1;
                if opened && rest.starts_with('`') {
                    out.pop();
                    rest = &rest[1..];
                }
                out.push_str(Marker::Example.text());
                n += 1;
            }
            None => {
                out.push(c);
                rest = &rest[c.len_utf8()..];
            }
        }
    }
    (out, n)
}

/// True when `value`, standing after the text `before` and before the
/// character `after`, is a number the chapters cite a source by: a line, or
/// the end of a range, after a file name with an extension and a colon, as
/// in `PLAN.md:120-125` or `lib.rs:88` ([`line_reference`]); or a transcript
/// turn, a `T` and its digits standing alone as a word or a code span, as in
/// `T123`. Only a number or a run of numbers can be cited, so an element's
/// whole text, such as `light 7 at 12,-3`, never is.
fn cited(before: &str, value: &str, after: Option<char>) -> bool {
    let number = value.split(',').enumerate().all(|(i, n)| {
        let digits = if i == 0 { n } else { n.strip_prefix('-').unwrap_or(n) };
        !digits.is_empty() && digits.bytes().all(|c| c.is_ascii_digit())
    });
    let turn = || {
        let starts = |c: char| c.is_whitespace() || "`([,".contains(c);
        let ends = |c: char| c.is_whitespace() || "`)],.;".contains(c);
        value.bytes().all(|c| c.is_ascii_digit())
            && before.strip_suffix('T').is_some_and(|t| t.chars().next_back().is_none_or(starts))
            && after.is_none_or(ends)
    };
    number && (line_reference(before) || turn())
}

/// True when `before` ends as a file's line reference does before its line,
/// `<name>.<ext>:`, or before the end of its range, `<name>.<ext>:<digits>-`:
/// the extension one to [`EXT_CHARS`] ASCII letters or digits after a dot,
/// and the name ending in a letter, a digit, `_` or `-`.
fn line_reference(before: &str) -> bool {
    let before = match before.strip_suffix('-') {
        Some(range) => match range.trim_end_matches(|c: char| c.is_ascii_digit()) {
            start if start.len() < range.len() => start,
            _ => return false,
        },
        None => before,
    };
    let Some(file) = before.strip_suffix(':') else { return false };
    let stem = file.trim_end_matches(|c: char| c.is_ascii_alphanumeric());
    let ext = file.len() - stem.len();
    let name = |c: char| c.is_ascii_alphanumeric() || c == '_' || c == '-';
    (1..=EXT_CHARS).contains(&ext) && stem.strip_suffix('.').is_some_and(|n| n.ends_with(name))
}

/// The puzzle values of a page (B-104): inside each `<article>`, the text of
/// every `<code>` and `<em>` element, its tags removed and its entities
/// decoded, and within it each number of [`VALUE_CHARS`] digits or more,
/// without its sign, and each run of numbers joined by commas; and the
/// whole text, trimmed, when it is [`VALUE_CHARS`] characters or longer on
/// one line and holds a digit or is made only of [`SYMBOLS`], two different
/// ones at least. A word in emphasis and an ellipsis are not values. A value
/// may appear more than once.
fn puzzle_values(html: &str) -> Vec<String> {
    let mut out = Vec::new();
    for article in article_bodies(html) {
        for inner in ["code", "em"].iter().flat_map(|name| elements(article, name)) {
            let text = decode(&strip_tags(inner));
            let text = text.trim();
            out.extend(numbers(text).into_iter().map(String::from));
            let symbols = text.chars().all(|c| SYMBOLS.contains(c))
                && text.chars().collect::<HashSet<_>>().len() >= 2;
            let whole = text.chars().count() >= VALUE_CHARS && !text.contains(['\n', '\r']);
            if whole && (text.contains(|c: char| c.is_ascii_digit()) || symbols) {
                out.push(text.to_string());
            }
        }
    }
    out
}

/// The numbers of `text` that are values: the digits of each number of
/// [`VALUE_CHARS`] digits or more, its sign left out, and each run of two or
/// more numbers joined by commas, with the minus signs inside it and none
/// before its first number.
fn numbers(text: &str) -> Vec<&str> {
    let b = text.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < b.len() {
        let Some(mut end) = digits_end(b, i) else {
            i += 1;
            continue;
        };
        let mut count = 1;
        let mut start = i;
        loop {
            if end - start >= VALUE_CHARS {
                out.push(&text[start..end]);
            }
            // The next number of the run: a comma, a minus or not, digits.
            let from = end + 1 + usize::from(b.get(end + 1) == Some(&b'-'));
            match b.get(end).filter(|&&c| c == b',').and_then(|_| digits_end(b, from)) {
                Some(next) => (start, end, count) = (from, next, count + 1),
                None => break,
            }
        }
        if count >= 2 {
            out.push(&text[i..end]);
        }
        i = end;
    }
    out
}

/// The end of the ASCII digits that start at `i` in `b`, when there are any.
fn digits_end(b: &[u8], i: usize) -> Option<usize> {
    let digits = b.get(i..)?.iter().take_while(|c| c.is_ascii_digit()).count();
    (digits > 0).then_some(i + digits)
}

/// The inner HTML of each `name` element of `html`, from its opening tag,
/// `<name>` or `<name ...>`, to the next `</name>`.
fn elements<'a>(html: &'a str, name: &str) -> Vec<&'a str> {
    let (open, close) = (format!("<{name}"), format!("</{name}>"));
    let mut out = Vec::new();
    let mut rest = html;
    while let Some(at) = rest.find(&open) {
        rest = &rest[at + open.len()..];
        if !rest.starts_with(|c: char| c == '>' || c.is_ascii_whitespace()) {
            continue;
        }
        let Some((_, body)) = rest.split_once('>') else { break };
        let (inner, tail) = body.split_once(close.as_str()).unwrap_or((body, ""));
        out.push(inner);
        rest = tail;
    }
    out
}

/// True when `line` holds `wanted`: contains it, or, for a blank `wanted`,
/// is blank too. Both are trimmed.
fn holds(line: &str, wanted: &str) -> bool {
    if wanted.is_empty() { line.is_empty() } else { line.contains(wanted) }
}

/// Which `lines` lie in a run that holds consecutive lines of a block.
fn example_lines(lines: &[&str], blocks: &[Vec<String>]) -> Vec<bool> {
    let mut hit = vec![false; lines.len()];
    for start in 0..lines.len() {
        for block in blocks {
            for k in 0..block.len() {
                let mut chars = 0;
                let mut longest = 0;
                let pairs = lines[start..].iter().zip(&block[k..]);
                for (len, (line, want)) in pairs.enumerate().map(|(i, p)| (i + 1, p)) {
                    if !holds(line, want) {
                        break;
                    }
                    chars += want.chars().count();
                    if len >= 2 && chars >= EXAMPLE_CHARS && !want.is_empty() && !block[k].is_empty() {
                        longest = len;
                    }
                }
                hit[start..start + longest].fill(true);
            }
        }
    }
    hit
}

/// Which `lines` hold [`INPUT_CHARS`] characters of an input line, or lie
/// in a run holding [`INPUT_RUN`] consecutive non-blank input lines.
fn input_lines(lines: &[&str], input: &[String], spans_: &HashSet<String>) -> Vec<bool> {
    let runs = input_run_lines(lines, input);
    lines.iter().zip(runs).map(|(l, run)| run || spans(l, INPUT_CHARS).any(|s| spans_.contains(s))).collect()
}

/// Which `lines` lie in a run holding [`INPUT_RUN`] consecutive non-blank
/// input lines.
fn input_run_lines(lines: &[&str], input: &[String]) -> Vec<bool> {
    let mut hit = vec![false; lines.len()];
    let runs: Vec<&[String]> = input.windows(INPUT_RUN).filter(|run| run.iter().all(|l| !l.is_empty())).collect();
    for start in 0..lines.len().saturating_sub(INPUT_RUN - 1) {
        let here = &lines[start..start + INPUT_RUN];
        if runs.iter().any(|run| here.iter().zip(run.iter()).all(|(line, l)| line.contains(l.as_str()))) {
            hit[start..start + INPUT_RUN].fill(true);
        }
    }
    hit
}

/// Which `lines` hold [`PROSE_WORDS`] consecutive words of the prose.
fn prose_lines(lines: &[&str], prose: &HashSet<String>) -> Vec<bool> {
    lines.iter().map(|l| words(l).windows(PROSE_WORDS).any(|w| prose.contains(&w.join(" ")))).collect()
}

/// Every run of `n` consecutive characters of `line`.
fn spans(line: &str, n: usize) -> impl Iterator<Item = &str> {
    let starts: Vec<usize> = line.char_indices().map(|(i, _)| i).chain([line.len()]).collect();
    (0..starts.len().saturating_sub(n)).map(move |i| &line[starts[i]..starts[i + n]])
}

/// The words of `text`: runs of letters, digits and apostrophes, in lower
/// case, with `’` read as `'`.
fn words(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut word = String::new();
    for c in text.chars().map(|c| if c == '\u{2019}' { '\'' } else { c }) {
        if c.is_alphanumeric() || c == '\'' {
            word.extend(c.to_lowercase());
        } else if !word.is_empty() {
            out.push(std::mem::take(&mut word));
        }
    }
    if !word.is_empty() {
        out.push(word);
    }
    out
}

/// The text of each `<article>` element of a page, outside `<pre>`, with
/// each tag read as a space and the entities decoded.
fn articles(html: &str) -> Vec<String> {
    article_bodies(html).into_iter().map(|article| decode(&untag(&without_pre(article)))).collect()
}

/// The inner HTML of each `<article>` element of a page.
fn article_bodies(html: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut rest = html;
    while let Some((_, after)) = rest.split_once("<article") {
        let body = after.split_once('>').map_or("", |(_, body)| body);
        let (article, tail) = body.split_once("</article>").unwrap_or((body, ""));
        out.push(article);
        rest = tail;
    }
    out
}

/// `html` without its `<pre>` elements.
fn without_pre(html: &str) -> String {
    let mut out = String::with_capacity(html.len());
    let mut rest = html;
    while let Some((before, after)) = rest.split_once("<pre") {
        out.push_str(before);
        rest = after.split_once("</pre>").map_or("", |(_, tail)| tail);
    }
    out.push_str(rest);
    out
}

/// `html` with each tag replaced by a space, so words in separate elements
/// stay apart.
fn untag(html: &str) -> String {
    let mut out = String::with_capacity(html.len());
    let mut rest = html;
    while let Some((text, after)) = rest.split_once('<') {
        out.push_str(text);
        out.push(' ');
        rest = after.split_once('>').map_or("", |(_, tail)| tail);
    }
    out.push_str(rest);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// Part 1: prose in an article, a three-line example block between paragraphs, and words
    /// outside the article. Part 2: a block with a blank line inside, and a block of two short
    /// lines.
    const PAGE1: &str = "<html><nav>one two three four five six seven eight nine ten eleven twelve</nav>\n\
        <article class=\"day-desc\"><h2>--- Day 1 ---</h2>\n\
        <p>The quick brown fox jumps over the <em>lazy</em> dog while the cat sleeps soundly.</p>\n\
        <pre><code>ex-one 11\nex-two 22\nex-three 33\n</code></pre>\n\
        <p>Santa's elves can't find the list of every gift they wrapped this year.</p>\n\
        <ul><li>alpha beta gamma delta epsilon zeta</li><li>eta theta iota kappa lambda mu</li></ul>\n\
        </article></html>\n";
    const PAGE2: &str = "<article><pre><code>seeds: 79 14\n\nsoil map: 1\n</code></pre>\n\
        <pre><code>abcd\nefgh\nijk\n</code></pre></article>\n";
    const INPUT: &str = "qzx 4401\nwvu 7720\nrtp 1183\n\nmnb 9056\nkjhgfdsa-long-input-row-0123456789-zyx\n";

    fn r() -> Redactor {
        Redactor::new(&["7001234".into(), "8002345".into(), "42".into()], &[PAGE1, PAGE2], INPUT)
    }

    fn red(text: &str) -> String {
        r().redact(text).0
    }

    fn counts(text: &str) -> [u32; 4] {
        let c = r().redact(text).1;
        Marker::ALL.map(|m| c.get(m))
    }

    #[test]
    fn the_markers_read_as_the_scoreboard_names_them() {
        let texts = Marker::ALL.map(Marker::text);
        assert_eq!(texts, ["[answer]", "[puzzle example removed]", "[input removed]", "[puzzle text removed]"]);
    }

    #[test]
    fn an_answer_of_three_characters_is_redactable_and_two_are_not() {
        assert!(redactable("abc") && redactable("1,2") && redactable("äöü"));
        assert!(!redactable("42") && !redactable("ä") && !redactable(""));
    }

    #[test]
    fn the_prose_is_each_articles_text_outside_pre_with_tags_as_spaces() {
        let page = "<p>out</p><article class=\"a\"><p>one<em>two</em></p><pre><code>x</code></pre>three \
                    &lt;four&gt;</article>mid<article>five<pre>open";
        assert_eq!(articles(page), [" one two  three <four>", "five"]);
        assert_eq!(articles("<article"), [""]);
        assert!(articles("<p>no article</p>").is_empty());
    }

    #[test]
    fn text_no_rule_finds_comes_back_byte_for_byte() {
        for text in ["", "plain\n", "a\r\nb\r\n", "no end", "\n\n  spaced  \n", "ex-one 11\n"] {
            assert_eq!(r().redact(text), (text.to_string(), Counts::default()), "{text:?}");
            assert_eq!(r().find(text), None, "{text:?}");
        }
    }

    #[test]
    fn an_answer_is_replaced_as_a_whole_word_and_not_inside_a_longer_word() {
        assert_eq!(red("got 7001234.\n"), "got [answer].\n");
        assert_eq!(red("7001234,8002345 (7001234)\n"), "[answer],[answer] ([answer])\n");
        assert_eq!(
            red("17001234 70012345 x7001234 7001234_ 7001234a\n"),
            "17001234 70012345 x7001234 7001234_ 7001234a\n"
        );
        assert_eq!(counts("a 7001234 b 8002345 c 7001234\n"), [3, 0, 0, 0]);
    }

    #[test]
    fn an_answer_shorter_than_three_characters_is_left_and_the_longest_answer_wins() {
        let r = Redactor::new(&["42".into(), "123".into(), "123-456".into(), "abc".into()], &[], "");
        assert_eq!(r.redact("42 abc 123-456 123\n").0, "42 [answer] [answer] [answer]\n");
        assert_eq!(r.redact("123-456\n").1.get(Marker::Answer), 1);
    }

    #[test]
    fn an_answer_whose_edge_is_not_a_word_character_needs_no_boundary_there() {
        let r = Redactor::new(&["-123".into(), "9-9".into()], &[], "");
        assert_eq!(r.redact("x-123 a9-9b\n").0, "x[answer] a9-9b\n");
        assert_eq!(r.redact("-123x (9-9)\n").0, "-123x ([answer])\n");
    }

    #[test]
    fn a_run_of_example_lines_becomes_one_marker_and_one_line_is_kept() {
        assert_eq!(red("Start\nex-one 11\nex-two 22\nex-three 33\nEnd\n"), "Start\n[puzzle example removed]\nEnd\n");
        assert_eq!(
            red("ex-two 22\nex-three 33\nBetween\nex-one 11\n"),
            "[puzzle example removed]\nBetween\nex-one 11\n"
        );
        assert_eq!(counts("ex-one 11\nex-two 22\n"), [0, 1, 0, 0]);
    }

    #[test]
    fn example_lines_must_be_consecutive_in_the_block() {
        let text = "ex-one 11\nex-three 33\nex-two 22\nex-one 11\n";
        assert_eq!(red(text), text);
    }

    #[test]
    fn an_example_run_holds_eight_characters_or_more() {
        // abcd + efgh is 8; efgh + ijk is 7.
        assert_eq!(red("abcd\nefgh\n"), "[puzzle example removed]\n");
        assert_eq!(red("efgh\nijk\n"), "efgh\nijk\n");
        assert_eq!(red("efgh\nijk\nx\n"), "efgh\nijk\nx\n");
        assert_eq!(red("abcd\nefgh\nijk\n"), "[puzzle example removed]\n");
    }

    #[test]
    fn an_example_line_quoted_indented_or_bulleted_still_counts_and_the_terminator_stays() {
        assert_eq!(red("- `ex-one 11`\n    \"ex-two 22\",\r\nEnd"), "[puzzle example removed]\r\nEnd");
        assert_eq!(red("Text\n```\n    ex-one 11\n    ex-two 22\n```"), "Text\n```\n[puzzle example removed]\n```");
        assert_eq!(red("ex-two 22\nex-three 33"), "[puzzle example removed]");
    }

    #[test]
    fn a_blank_block_line_matches_only_a_blank_line_and_no_run_ends_on_one() {
        assert_eq!(red("seeds: 79 14\n\nsoil map: 1\n"), "[puzzle example removed]\n");
        for text in ["seeds: 79 14\n\nmore\n", "seeds: 79 14\nfiller\nsoil map: 1\n", "\nsoil map: 1\n"] {
            assert_eq!(red(text), text);
        }
    }

    #[test]
    fn example_runs_that_touch_become_one_marker() {
        assert_eq!(red("ex-one 11\nex-two 22\nabcd\nefgh\n"), "[puzzle example removed]\n");
        assert_eq!(counts("ex-one 11\nex-two 22\nabcd\nefgh\n"), [0, 1, 0, 0]);
    }

    #[test]
    fn a_line_holding_24_characters_of_an_input_line_is_input_and_23_are_not() {
        assert_eq!(red("see kjhgfdsa-long-input-row- end\n"), "[input removed]\n");
        assert_eq!(red("see kjhgfdsa-long-input-row end\n"), "see kjhgfdsa-long-input-row end\n");
        assert_eq!(red("x -input-row-0123456789-zyx\n"), "[input removed]\n");
    }

    #[test]
    fn three_consecutive_input_lines_are_each_replaced_and_two_are_kept() {
        assert_eq!(
            red("a\nqzx 4401\n- wvu 7720\nrtp 1183,\nb\n"),
            "a\n[input removed]\n[input removed]\n[input removed]\nb\n"
        );
        assert_eq!(counts("qzx 4401\nwvu 7720\nrtp 1183\n"), [0, 0, 3, 0]);
        for text in ["qzx 4401\nwvu 7720\n", "wvu 7720\nrtp 1183\nmnb 9056\n", "qzx 4401\nwvu 7720\nx\nrtp 1183\n"] {
            assert_eq!(red(text), text, "{text:?}");
        }
    }

    #[test]
    fn twelve_consecutive_words_of_prose_are_replaced_and_eleven_are_kept() {
        assert_eq!(
            red("As noted, the QUICK brown fox jumps over the lazy dog; while the cat!\n"),
            "[puzzle text removed]\n"
        );
        let eleven = "we saw the quick brown fox jumps over the lazy dog while a cat\n";
        assert_eq!(red(eleven), eleven);
        assert_eq!(counts("the quick brown fox jumps over the lazy dog while the cat\n"), [0, 0, 0, 1]);
    }

    #[test]
    fn prose_keeps_apostrophes_spans_tags_and_leaves_out_pre_and_text_outside_the_article() {
        assert_eq!(
            red("Santa’s elves can't find the list of every gift they wrapped this\n"),
            "[puzzle text removed]\n"
        );
        assert_eq!(
            red("alpha beta gamma delta epsilon zeta eta theta iota kappa lambda mu\n"),
            "[puzzle text removed]\n"
        );
        let outside = "one two three four five six seven eight nine ten eleven twelve\n";
        assert_eq!(red(outside), outside);
        let split = "santa s elves can t find the list of every gift they wrapped\n";
        assert_eq!(red(split), split);
    }

    #[test]
    fn a_line_two_rules_find_takes_the_first_marker_and_its_answers_are_not_counted() {
        let r = Redactor::new(
            &["4401".into()],
            &["<article><pre><code>qzx 4401\nwvu 7720\n</code></pre></article>"],
            INPUT,
        );
        assert_eq!(r.redact("qzx 4401\nwvu 7720\nrtp 1183\n").0, "[puzzle example removed]\n[input removed]\n");
        assert_eq!(r.redact("qzx 4401\nwvu 7720\nrtp 1183\n").1, {
            let mut c = Counts::default();
            c.add(Marker::Example, 1);
            c.add(Marker::Input, 1);
            c
        });
        let both = "the quick brown fox jumps over the lazy dog while the cat 7001234\n";
        assert_eq!(counts(both), [0, 0, 0, 1]);
    }

    #[test]
    fn the_gate_finds_each_rule_in_raw_text_and_nothing_in_redacted_text() {
        let raw = [
            ("got 7001234\n", Marker::Answer),
            ("ex-one 11\nex-two 22\n", Marker::Example),
            ("qzx 4401\nwvu 7720\nrtp 1183\n", Marker::Input),
            ("the quick brown fox jumps over the lazy dog while the cat\n", Marker::Prose),
            ("the quick brown fox jumps over the lazy dog while the cat 7001234\n", Marker::Answer),
        ];
        for (text, marker) in raw {
            assert_eq!(r().find(text), Some(marker), "{text:?}");
            assert_eq!(r().find(&r().redact(text).0), None, "{text:?}");
        }
        // A marker that a rule would find again fails the gate.
        let odd = Redactor::new(&["answer".into()], &[], "");
        assert_eq!(odd.find(&odd.redact("an answer\n").0), Some(Marker::Answer));
    }

    fn records(accepted: &[&str], answers: &[&str]) -> RecordRedactor {
        let own = |s: &[&str]| s.iter().map(|a| a.to_string()).collect::<Vec<_>>();
        RecordRedactor::new(&own(accepted), &own(answers))
    }

    fn redacted(r: &RecordRedactor, value: serde_json::Value) -> (serde_json::Value, u32) {
        let mut value = value;
        let n = r.redact(&mut value);
        (value, n)
    }

    #[test]
    fn a_records_accepted_answer_is_replaced_anywhere_the_longest_first() {
        let r = records(&["123", "12345"], &[]);
        let text = json!("a12345b 123 x1234, 1123");
        assert_eq!(redacted(&r, text), (json!("a[answer]b [answer] x[answer]4, 1[answer]"), 4));
    }

    #[test]
    fn a_records_answer_of_three_characters_is_replaced_as_a_whole_word_and_two_are_left() {
        let r = records(&[], &["9003003", "42", " 555 "]);
        let text = json!("wrong 9003003, (555) 19003003 90030039 short 42");
        assert_eq!(redacted(&r, text), (json!("wrong [answer], ([answer]) 19003003 90030039 short 42"), 2));
    }

    #[test]
    fn an_accepted_answer_goes_first_and_is_counted_once() {
        let r = records(&["3100555"], &["3100555", "9003003"]);
        assert_eq!(redacted(&r, json!("x3100555 9003003")), (json!("x[answer] [answer]"), 2));
    }

    #[test]
    fn every_string_of_a_row_is_redacted_at_any_depth_and_keys_and_numbers_are_left() {
        let r = records(&["3100555"], &[]);
        let row = json!({
            "key-3100555": "3100555", "n": 3100555, "f": 0.31005559, "b": true, "z": null,
            "a": [{"d": "x3100555"}, ["3100555 3100555", 3100555]],
        });
        let want = json!({
            "key-3100555": "[answer]", "n": 3100555, "f": 0.31005559, "b": true, "z": null,
            "a": [{"d": "x[answer]"}, ["[answer] [answer]", 3100555]],
        });
        assert_eq!(redacted(&r, row), (want, 4));
    }

    #[test]
    fn a_blank_accepted_answer_replaces_nothing() {
        let r = records(&["", "  "], &[""]);
        assert_eq!(redacted(&r, json!("text")), (json!("text"), 0));
    }

    // In the texts below `\\n` is the two characters backslash and n, as a string literal in
    // a design file writes them.

    #[test]
    fn a_line_whose_escapes_join_example_lines_is_replaced_whole_by_one_marker() {
        assert_eq!(red("Start\n- `f(\"ex-one 11\\nex-two 22\")`\nEnd\n"), "Start\n[puzzle example removed]\nEnd\n");
        assert_eq!(counts("f(\"ex-one 11\\nex-two 22\\nex-three 33\")\n"), [0, 1, 0, 0]);
        // abcd and efgh are eight characters; the answer in the replaced line is not counted.
        assert_eq!(red("x(\"abcd\\nefgh\") 7001234\r\nEnd"), "[puzzle example removed]\r\nEnd");
        assert_eq!(counts("x(\"abcd\\nefgh\") 7001234\n"), [0, 1, 0, 0]);
    }

    #[test]
    fn a_line_whose_escapes_join_three_input_lines_is_replaced_whole_by_one_marker() {
        assert_eq!(red("a\nrun(\"qzx 4401\\nwvu 7720\\nrtp 1183\")\nb\n"), "a\n[input removed]\nb\n");
        assert_eq!(counts("run(\"qzx 4401\\nwvu 7720\\nrtp 1183\")\n"), [0, 0, 1, 0]);
    }

    #[test]
    fn a_line_whose_pieces_hold_no_run_is_kept_and_a_line_with_no_escape_is_one_piece() {
        for text in [
            "f(\"ex-one 11\\nnothing\")\n",
            "f(\"ex-two 22\\nex-one 11\")\n",
            "f(\"ex-one 11\\nother\\nex-two 22\")\n",
            // efgh and ijk are seven characters.
            "f(\"efgh\\nijk\")\n",
            "f(\"qzx 4401\\nwvu 7720\")\n",
            // The input's blank line ends every run.
            "f(\"wvu 7720\\nrtp 1183\\n\\nmnb 9056\")\n",
            "ex-one 11 ex-two 22\n",
            "qzx 4401 wvu 7720 rtp 1183\n",
        ] {
            assert_eq!(red(text), text, "{text:?}");
            assert_eq!(r().find(text), None, "{text:?}");
        }
    }

    #[test]
    fn each_piece_is_trimmed_so_a_piece_of_spaces_matches_a_blank_example_line() {
        let r = Redactor::new(&[], &["<article><pre><code>left 1\n\nright 2\n</code></pre></article>"], "");
        assert_eq!(r.redact("f(\"left 1\\n   \\nright 2\")\n").0, "[puzzle example removed]\n");
        assert_eq!(r.redact("f(\"left 1\\n  x  \\nright 2\")\n").0, "f(\"left 1\\n  x  \\nright 2\")\n");
    }

    #[test]
    fn a_line_whose_pieces_hold_a_run_takes_the_first_marker_of_example_input_and_prose() {
        // The line holds 24 characters of an input line; its pieces hold an example run.
        assert_eq!(counts("kjhgfdsa-long-input-row-0123456789-zyx ex-one 11\\nex-two 22\n"), [0, 1, 0, 0]);
        // The pieces hold an example run and an input run.
        assert_eq!(counts("f(\"ex-one 11\\nex-two 22\\nqzx 4401\\nwvu 7720\\nrtp 1183\")\n"), [0, 1, 0, 0]);
        // The line holds twelve words of prose; its pieces hold an input run.
        let prose = "the quick brown fox jumps over the lazy dog while the cat qzx 4401\\nwvu 7720\\nrtp 1183\n";
        assert_eq!(red(prose), "[input removed]\n");
    }

    #[test]
    fn example_runs_in_pieces_and_across_lines_that_touch_become_one_marker() {
        assert_eq!(red("ex-one 11\nex-two 22\nf(\"abcd\\nefgh\")\nEnd\n"), "[puzzle example removed]\nEnd\n");
        assert_eq!(counts("ex-one 11\nex-two 22\nf(\"abcd\\nefgh\")\n"), [0, 1, 0, 0]);
    }

    #[test]
    fn the_gate_reads_a_line_at_its_escapes_as_the_scrub_does() {
        let raw = [
            ("f(\"ex-one 11\\nex-two 22\")\n", Marker::Example),
            ("f(\"qzx 4401\\nwvu 7720\\nrtp 1183\")\n", Marker::Input),
        ];
        for (text, marker) in raw {
            assert_eq!(r().find(text), Some(marker), "{text:?}");
            assert_eq!(r().find(&r().redact(text).0), None, "{text:?}");
        }
    }

    #[test]
    fn counts_add_up() {
        let mut a = r().redact("7001234\nqzx 4401\nwvu 7720\nrtp 1183\n").1;
        a += r().redact("8002345\nex-one 11\nex-two 22\n").1;
        assert_eq!(Marker::ALL.map(|m| a.get(m)), [2, 1, 3, 0]);
    }

    // B-104: puzzle values quoted inline.

    /// Values in `<code>` and `<em>`, one nested and one with an entity, words and an ellipsis
    /// that are not values, a block of two lines, and a value outside the article.
    const VALUES_PAGE: &str = "<p><code>outside 777</code></p><article class=\"day-desc\">\n\
        <p>Start at <code>light 7 at 12,-3</code>, add <em>42</em> to <code><em>4361</em></code>.</p>\n\
        <p>Walk <code class=\"x\">^v^&gt;</code>, then <em class=\"star\">-905</em> and <em>every</em> \
        <code>...</code> <code>vv</code> <code>v.v</code> <code>x=1</code> <code>a,b</code>.</p>\n\
        <pre><code>2,5,1 x\n<em>300</em> 1,2,-30\n</code></pre><emphasis>888</emphasis>\n\
        </article>\n";

    /// The marker of an inline value.
    const M: &str = "[puzzle example removed]";

    fn vr() -> Redactor {
        Redactor::new(&["7001234".into()], &[VALUES_PAGE], "")
    }

    #[test]
    fn a_pages_values_are_its_code_and_em_texts_their_long_numbers_and_comma_runs() {
        let mut got = puzzle_values(VALUES_PAGE);
        got.sort();
        got.dedup();
        let mut want = [
            "light 7 at 12,-3", "12,-3", "4361", "^v^>", "-905", "905", "v.v", "x=1", "2,5,1", "300", "1,2,-30",
        ]
        .map(String::from)
        .to_vec();
        want.sort();
        assert_eq!(got, want);
        assert!(puzzle_values("<code>4361</code><em>905</em>").is_empty());
        // A long number inside a run is a value on its own, without the comma before it.
        assert_eq!(puzzle_values("<article><code>a 7,905</code></article>"), ["905", "7,905", "a 7,905"]);
    }

    #[test]
    fn a_value_is_replaced_where_no_digit_stands_beside_it_inside_a_word_too() {
        let (out, counts) = vr().redact("a 4361, x4361y 14361 43611 light 7 at 12,-3 and 12,-3!\n");
        assert_eq!(out, format!("a {M}, x{M}y 14361 43611 {M} and {M}!\n"));
        assert_eq!((counts.inline(), counts.get(Marker::Example)), (4, 0));
        assert_eq!(vr().redact("42 every ... vv 1,2 7001234\n").0, "42 every ... vv 1,2 [answer]\n");
    }

    #[test]
    fn a_code_span_whose_whole_text_is_a_value_becomes_the_marker() {
        assert_eq!(
            vr().redact("`4361` `f(4361)` `a`4361`b` `^v^>`\n").0,
            format!("{M} `f({M})` `a`{M}`b` {M}\n")
        );
    }

    #[test]
    fn a_value_that_another_replacement_frees_is_replaced_too_and_lines_stay() {
        let (out, counts) = vr().redact("^v^>300\n\nv.v4361x\r\n");
        assert_eq!(out, format!("{M}{M}\n\n{M}{M}x\r\n"));
        assert_eq!(counts.inline(), 4);
        assert_eq!(vr().find(&out), None);
    }

    #[test]
    fn the_gate_finds_a_free_value_as_an_example_and_nothing_once_redacted() {
        for text in ["got 4361\n", "x\n^v^>\n", "`1,2,-30`\n", "-905\n"] {
            assert_eq!(vr().find(text), Some(Marker::Example), "{text:?}");
            assert_eq!(vr().find(&vr().redact(text).0), None, "{text:?}");
        }
        assert_eq!(vr().find("14361 3000 42 every ... vv\n"), None);
        assert_eq!(vr().find("got 7001234 and 4361\n"), Some(Marker::Answer));
    }

    /// `c` as a page writes it.
    fn entity(c: char) -> String {
        match c {
            '<' => "&lt;".into(),
            '>' => "&gt;".into(),
            c => c.into(),
        }
    }

    #[test]
    fn no_marker_holds_a_value_however_the_symbols_pair_up() {
        let pairs: Vec<String> = SYMBOLS
            .chars()
            .flat_map(|a| SYMBOLS.chars().filter(move |&b| b != a).map(move |b| [a, b, b]))
            .map(|v| format!("<code>{}</code>", v.iter().map(|&c| entity(c)).collect::<String>()))
            .collect();
        let r = Redactor::new(&[], &[&format!("<article>{}</article>", pairs.concat())], "");
        assert_eq!(r.find("a #.. and v-- b\n"), Some(Marker::Example), "the page holds values");
        for m in Marker::ALL {
            assert_eq!(r.find(m.text()), None, "{m:?}");
            assert_eq!(r.redact(m.text()), (m.text().to_string(), Counts::default()), "{m:?}");
        }
    }

    #[test]
    fn inline_values_add_up_apart_from_the_example_marker() {
        let mut a = vr().redact("4361\n").1;
        a += vr().redact("905 and -905\n").1;
        assert_eq!(a.inline(), 3);
        assert_eq!(Marker::ALL.map(|m| a.get(m)), [0, 0, 0, 0]);
    }

    #[test]
    fn a_number_is_a_value_without_its_sign_so_a_pages_minus_905_catches_a_bare_905() {
        let r = Redactor::new(&[], &["<article><p>It ends at <code>x=-905</code>.</p></article>"], "");
        assert_eq!(r.redact("got 905 and -905, x=-905\n").0, format!("got {M} and -{M}, {M}\n"));
        assert_eq!(r.find("got 905\n"), Some(Marker::Example));
    }

    #[test]
    fn a_run_keeps_the_signs_inside_it_but_not_one_before_its_first_number() {
        let page = "<article><code>-1,2,-305 ex-alpha-121</code></article>";
        assert_eq!(puzzle_values(page), ["305", "1,2,-305", "121", "-1,2,-305 ex-alpha-121"]);
    }

    #[test]
    fn a_number_or_run_cited_as_a_files_line_or_range_end_is_left() {
        let refs = "See PLAN.md:4361, lib.rs:120-4361, src/a_b.rs:300, a_.md:4361, a-.md:4361 and x.yz123:1,2,-30.\n";
        assert_eq!(vr().redact(refs), (refs.to_string(), Counts::default()));
        assert_eq!(vr().find(refs), None);
        // No extension, no name, an extension of six, a minus with no line before it, and
        // values that are no number: each replaced.
        let (out, counts) = vr().redact("x:4361 y:-4361 .md:4361 a.:4361 PLAN.mdxyza:4361 a.md:-4361\n");
        assert_eq!(out, format!("x:{M} y:-{M} .md:{M} a.:{M} PLAN.mdxyza:{M} a.md:-{M}\n"));
        assert_eq!(counts.inline(), 6);
        assert_eq!(vr().redact("a.md:^v^> a.md:-905 a.md:x=1\n").0, format!("a.md:{M} a.md:{M} a.md:{M}\n"));
        assert_eq!(vr().find("x:4361\n"), Some(Marker::Example));
    }

    #[test]
    fn a_transcript_turn_standing_alone_is_left() {
        let turns = "T4361 (T4361) [T4361] ,T4361, `T4361`; T300.\n";
        assert_eq!(vr().redact(turns), (turns.to_string(), Counts::default()));
        assert_eq!(vr().find(turns), None);
        let (out, counts) = vr().redact("xT4361 T4361x T4361: T-4361 T^v^> T1,2,-30 T300\n");
        assert_eq!(out, format!("xT{M} T{M}x T{M}: T-{M} T{M} T{M} T300\n"));
        assert_eq!(counts.inline(), 6);
        assert_eq!(vr().find("T4361x\n"), Some(Marker::Example));
    }
}
