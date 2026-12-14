//! The filter's black list, in data-diode terms: what published code must
//! never hold. It holds the day's accepted answers and, since B-62, the
//! puzzle's example blocks and its input, read from the cache the intake
//! keeps outside every repo (`day-DD/page-part1.html`, `page-part2.html` and
//! `input.txt`). Tests built from the examples belong in the private repo
//! (ADR-0008).
//!
//! An example block is the text of a `<pre><code>` element, its tags removed
//! and `&lt;`, `&gt;` and `&amp;` decoded, as trimmed lines without blank
//! lines at either end; a block of fewer than two non-blank lines is not one.
//! A text leaks a block when consecutive lines of it hold the block's lines in
//! order, and leaks the input when consecutive lines hold any three
//! consecutive non-blank lines of `input.txt`, trimmed. A line holds another
//! when it contains it, so a line in quotes, ending in a `\n\` continuation
//! or behind a comment marker still counts.
//!
//! Since B-77, a text line that holds the two characters `\n` is also read
//! as the pieces it splits into at each such escape, each trimmed, so an
//! example or input written in one string literal is found. The reading is
//! the redactor's [`escaped_run`], the one the markdown's scrub and gate use.
//! A text line whose pieces hold an example run, two or more pieces holding
//! consecutive lines of one block with eight characters or more of them
//! together, fails `example-block`; one whose pieces hold three consecutive
//! non-blank input lines fails `input-run`. A text line with no `\n` is
//! compared whole, as above.
//!
//! Since B-67, [`Check`] names the check a line's code failed, so the line
//! can be withheld and named on the scoreboard, and [`Cache`] hands the same
//! pages and input to the [`Redactor`] that scrubs the markdown.

use std::fs;
use std::io::ErrorKind;
use std::path::Path;

use crate::Error;
use crate::filter::contains_answer;
use crate::redact::{Marker, Redactor, escaped_run};

/// What published code must not hold. [`Blacklist::answers`] holds only the
/// accepted answers, as the filter checked before B-62.
#[derive(Debug, Clone, Default)]
pub struct Blacklist {
    pub(crate) answers: Vec<String>,
    examples: Vec<Vec<String>>,
    /// The input's lines, trimmed, blank ones kept so no run spans them.
    input: Vec<String>,
}

/// How many consecutive input lines make a leak.
const INPUT_RUN: usize = 3;

impl Blacklist {
    /// Only the accepted answers.
    pub fn answers(answers: &[String]) -> Blacklist {
        Blacklist { answers: answers.to_vec(), ..Blacklist::default() }
    }

    /// The accepted answers, the example blocks of `pages` and the input.
    pub fn new(answers: &[String], pages: &[&str], input: &str) -> Blacklist {
        Blacklist {
            answers: answers.to_vec(),
            examples: pages.iter().flat_map(|p| example_blocks(p)).collect(),
            input: input.lines().map(|l| l.trim().to_string()).collect(),
        }
    }

    /// The accepted answers and the day's cache in `cache_dir`. Fails with
    /// [`Error::Cache`] when the cache holds neither page or no input, so the
    /// check cannot pass for want of them.
    pub fn read(cache_dir: &Path, answers: &[String]) -> Result<Blacklist, Error> {
        Cache::read(cache_dir).map(|cache| cache.blacklist(answers))
    }

    /// The first check `bytes` fail: an accepted answer anywhere, an example
    /// block or a text line whose pieces hold an example run, then a run of
    /// the input on consecutive lines or in a text line's pieces.
    pub(crate) fn find(&self, bytes: &[u8]) -> Option<Check> {
        if contains_answer(bytes, &self.answers) {
            return Some(Check::Answer);
        }
        let text = String::from_utf8_lossy(bytes);
        let lines: Vec<&str> = text.lines().collect();
        let escaped: Vec<Marker> = lines.iter().filter_map(|l| escaped_run(l, &self.examples, &self.input)).collect();
        if self.examples.iter().any(|block| holds(&lines, block)) || escaped.contains(&Marker::Example) {
            return Some(Check::ExampleBlock);
        }
        let mut runs = self.input.windows(INPUT_RUN).filter(|run| run.iter().all(|l| !l.is_empty()));
        (runs.any(|run| holds(&lines, run)) || escaped.contains(&Marker::Input)).then_some(Check::InputRun)
    }

    /// Fails with [`Error::Leak`] when `bytes` hold an accepted answer, an
    /// example block or a run of the input. The message names `what`, never
    /// what leaked.
    pub(crate) fn check(&self, what: &str, bytes: &[u8]) -> Result<(), Error> {
        let Some(check) = self.find(bytes) else { return Ok(()) };
        let found = match check {
            Check::Answer => "an accepted answer",
            Check::ExampleBlock => "an example block of the puzzle",
            Check::InputRun => "a run of the puzzle input",
        };
        Err(Error::Leak(format!("{found} appears in {what}")))
    }
}

/// The check a published text failed, named as the scoreboard names it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Check {
    Answer,
    ExampleBlock,
    InputRun,
}

impl Check {
    /// `answer`, `example-block` or `input-run`.
    pub fn name(self) -> &'static str {
        match self {
            Check::Answer => "answer",
            Check::ExampleBlock => "example-block",
            Check::InputRun => "input-run",
        }
    }
}

/// The day's puzzle as the intake caches it: its pages and its input.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Cache {
    pub pages: Vec<String>,
    pub input: String,
}

impl Cache {
    /// Reads `page-part1.html`, `page-part2.html` and `input.txt` from
    /// `cache_dir`. Fails with [`Error::Cache`] when it holds neither page or
    /// no input, so no check can pass for want of them.
    pub fn read(cache_dir: &Path) -> Result<Cache, Error> {
        let mut pages = Vec::new();
        for name in ["page-part1.html", "page-part2.html"] {
            pages.extend(read_cached(&cache_dir.join(name))?);
        }
        if pages.is_empty() {
            return Err(Error::Cache(format!("no cached page in {}", cache_dir.display())));
        }
        let input = read_cached(&cache_dir.join("input.txt"))?
            .ok_or_else(|| Error::Cache(format!("no cached input in {}", cache_dir.display())))?;
        Ok(Cache { pages, input })
    }

    /// The black list for code: `answers`, this puzzle's examples and input.
    pub fn blacklist(&self, answers: &[String]) -> Blacklist {
        Blacklist::new(answers, &self.page_texts(), &self.input)
    }

    /// The redaction rules for markdown: `answers`, this puzzle's examples,
    /// input and prose.
    pub fn redactor(&self, answers: &[String]) -> Redactor {
        Redactor::new(answers, &self.page_texts(), &self.input)
    }

    fn page_texts(&self) -> Vec<&str> {
        self.pages.iter().map(String::as_str).collect()
    }
}

/// True when consecutive `lines` contain the lines of `block`, in order.
fn holds(lines: &[&str], block: &[String]) -> bool {
    lines.windows(block.len()).any(|w| w.iter().zip(block).all(|(line, b)| line.contains(b.as_str())))
}

/// A cached file's text, or `None` when it is not there.
fn read_cached(path: &Path) -> Result<Option<String>, Error> {
    match fs::read_to_string(path) {
        Ok(text) => Ok(Some(text)),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(None),
        Err(e) => Err(Error::Io(format!("reading {}: {e}", path.display()))),
    }
}

const BLOCK_OPEN: &str = "<pre><code>";
const BLOCK_CLOSE: &str = "</code>";

/// The example blocks of a puzzle page.
pub(crate) fn example_blocks(html: &str) -> Vec<Vec<String>> {
    let mut blocks = Vec::new();
    let mut rest = html;
    while let Some(open) = rest.find(BLOCK_OPEN) {
        let body = &rest[open + BLOCK_OPEN.len()..];
        let end = body.find(BLOCK_CLOSE).unwrap_or(body.len());
        let text = decode(&strip_tags(&body[..end]));
        let mut lines: Vec<String> = text.lines().map(|l| l.trim().to_string()).collect();
        while lines.last().is_some_and(String::is_empty) {
            lines.pop();
        }
        let first = lines.iter().position(|l| !l.is_empty()).unwrap_or(lines.len());
        lines.drain(..first);
        if lines.iter().filter(|l| !l.is_empty()).count() >= 2 {
            blocks.push(lines);
        }
        rest = &body[end..];
    }
    blocks
}

/// `html` without its tags. AoC marks parts of an example with `<em>`.
pub(crate) fn strip_tags(html: &str) -> String {
    let mut out = String::with_capacity(html.len());
    let mut rest = html;
    while let Some(lt) = rest.find('<') {
        out.push_str(&rest[..lt]);
        rest = rest[lt..].find('>').map_or("", |gt| &rest[lt + gt + 1..]);
    }
    out.push_str(rest);
    out
}

/// Decodes `&lt;`, `&gt;` and `&amp;` in one pass, so `&amp;lt;` is `&lt;`.
pub(crate) fn decode(text: &str) -> String {
    const ENTITIES: [(&str, char); 3] = [("&lt;", '<'), ("&gt;", '>'), ("&amp;", '&')];
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(amp) = rest.find('&') {
        out.push_str(&rest[..amp]);
        let after = &rest[amp..];
        let (c, len) = ENTITIES.iter().find(|(e, _)| after.starts_with(e)).map_or(('&', 1), |&(e, c)| (c, e.len()));
        out.push(c);
        rest = &after[len..];
    }
    out.push_str(rest);
    out
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::PathBuf;

    use super::*;

    /// An inline `<code>`, a block with markup, an entity written twice over and a blank line
    /// inside, a one-line block, and a block of one line between blank ones.
    const PAGE: &str = "<article><p>Use <code>a &lt; b</code> and <code>c</code>.</p>\n\
                        <pre><code>\n  x &amp;lt; <em>y</em>  \n\nz &gt; 1\n\n</code></pre>\n\
                        <pre><code>only-one</code></pre>\n\
                        <pre><code>\n\nlonely\n\n</code></pre>\n</article>\n";

    fn leaks(b: &Blacklist, text: &str) -> bool {
        match b.check("f", text.as_bytes()) {
            Ok(()) => false,
            Err(Error::Leak(_)) => true,
            Err(e) => panic!("{e:?}"),
        }
    }

    #[test]
    fn an_example_block_is_the_trimmed_text_of_a_pre_code_without_its_tags_or_its_blank_ends() {
        assert_eq!(example_blocks(PAGE), [["x &lt; y", "", "z > 1"].map(String::from).to_vec()]);
        assert_eq!(example_blocks("<pre><code>a\nb"), [["a", "b"].map(String::from).to_vec()]);
        assert!(example_blocks("<p>no blocks</p>").is_empty());
    }

    #[test]
    fn an_example_block_on_consecutive_lines_leaks_however_its_lines_are_wrapped() {
        let b = Blacklist::new(&[], &[PAGE], "");
        assert!(leaks(&b, "const E: &str = \"\\\n    x &lt; y\\n\\\n\\n\\\n    z > 1\\n\";\n"));
        assert!(leaks(&b, "fn f() {}\n// x &lt; y\n\n// z > 1"));
        assert!(!leaks(&b, "x &lt; y\nother\n\nz > 1\n"));
        assert!(!leaks(&b, "z > 1\n\nx &lt; y\n"));
        assert!(!leaks(&b, "x &lt; y\n\n"));
        assert!(!leaks(&b, "only-one\nlonely\n"));
    }

    #[test]
    fn three_consecutive_non_blank_input_lines_leak_and_a_run_through_a_blank_line_does_not() {
        let b = Blacklist::new(&[], &[], " a1\nb2 \n\nc3\n d4\ne5 \n");
        assert!(!leaks(&b, "a1\nb2\nc3\n"));
        assert!(!leaks(&b, "c3\nd4\n"));
        assert!(!leaks(&b, "c3\nd4\nx\ne5\n"));
        assert!(leaks(&b, "x\n  // c3,\n\"d4\"\ne5"));
    }

    #[test]
    fn answers_leak_as_before() {
        let b = Blacklist::new(&["4001111".into()], &[PAGE], "a1\nb2\nc3\n");
        assert!(leaks(&b, "x 4001111 y"));
        assert!(!leaks(&b, "x 400111 y"));
        assert!(leaks(&Blacklist::answers(&["4001111".into()]), "4001111"));
    }

    #[test]
    fn a_leak_names_the_file_and_never_the_text() {
        let b = Blacklist::new(&[], &[PAGE], "a1\nb2\nc3\n");
        for text in ["x &lt; y\n\nz > 1\n", "a1\nb2\nc3\n"] {
            let Err(Error::Leak(m)) = b.check("src/f.rs", text.as_bytes()) else { panic!("no leak in {text:?}") };
            assert!(m.contains("src/f.rs"), "{m}");
            assert!(!m.contains("x &lt; y") && !m.contains("a1"), "{m}");
        }
    }

    #[test]
    fn each_check_has_the_name_the_scoreboard_gives_it_and_find_names_the_first_failed() {
        let names = [Check::Answer, Check::ExampleBlock, Check::InputRun].map(Check::name);
        assert_eq!(names, ["answer", "example-block", "input-run"]);
        let b = Blacklist::new(&["4001111".into()], &[PAGE], "a1\nb2\nc3\n");
        assert_eq!(b.find(b"clean"), None);
        assert_eq!(b.find(b"x &lt; y\n\nz > 1\n4001111"), Some(Check::Answer));
        assert_eq!(b.find(b"x &lt; y\n\nz > 1\na1\nb2\nc3\n"), Some(Check::ExampleBlock));
        assert_eq!(b.find(b"a1\nb2\nc3\n"), Some(Check::InputRun));
    }

    #[test]
    fn the_cache_gives_the_black_list_and_the_redactor_the_same_puzzle() {
        let cache = Cache { pages: vec![PAGE.to_string()], input: "a1\nb2\nc3\n".into() };
        assert!(leaks(&cache.blacklist(&["777".into()]), "777"));
        assert!(leaks(&cache.blacklist(&[]), "x &lt; y\n\nz > 1\n"));
        assert!(leaks(&cache.blacklist(&[]), "a1\nb2\nc3\n"));
        let r = cache.redactor(&["777".into()]);
        assert_eq!(r.redact("777\nx &lt; y\n\nz > 1\na1\nb2\nc3\n").0, "[answer]\n[puzzle example removed]\n[input removed]\n[input removed]\n[input removed]\n");
    }

    // In the texts below `\\n` is the two characters backslash and n, as Rust source writes
    // them in a string literal.

    /// A three-line example block and four input lines.
    const ESC_PAGE: &str = "<pre><code>left 1\nmid 22\nright 333\n</code></pre>";
    const ESC_INPUT: &str = "in-1\nin-2\nin-3\nin-4\n";

    #[test]
    fn a_line_whose_escapes_join_two_example_lines_fails_example_block_without_the_whole_block() {
        let b = Blacklist::new(&[], &[ESC_PAGE], ESC_INPUT);
        assert_eq!(b.find(b"pub const E: &str = \"left 1\\nmid 22\";\n"), Some(Check::ExampleBlock));
        assert_eq!(b.find(b"fn f() {}\n    \"mid 22\\nright 333\\n\",\n"), Some(Check::ExampleBlock));
        assert!(leaks(&b, "f(\"left 1\\nmid 22\")"));
        // Text lines with no escape are compared whole, as B-62 says: two of the three pass.
        assert_eq!(b.find(b"left 1\nmid 22\n"), None);
        for kept in ["\"left 1\\nright 333\"", "\"mid 22\\nleft 1\"", "\"left 1\\nnone\"", "\"left 1 mid 22\""] {
            assert_eq!(b.find(kept.as_bytes()), None, "{kept}");
        }
    }

    #[test]
    fn a_line_whose_escapes_join_three_input_lines_fails_input_run_and_two_pass() {
        let b = Blacklist::new(&[], &[ESC_PAGE], ESC_INPUT);
        assert_eq!(b.find(b"pub const I: &str = \"in-2\\nin-3\\nin-4\\n\";\n"), Some(Check::InputRun));
        assert!(leaks(&b, "f(\"in-1\\nin-2\\nin-3\")"));
        assert_eq!(b.find(b"\"in-1\\nin-2\"\n\"in-4\"\n"), None);
    }

    #[test]
    fn an_escaped_example_run_fails_before_an_input_run_and_after_an_answer() {
        let b = Blacklist::new(&["4001111".into()], &[ESC_PAGE], ESC_INPUT);
        assert_eq!(b.find(b"\"in-1\\nin-2\\nin-3\"\n\"left 1\\nmid 22\"\n"), Some(Check::ExampleBlock));
        assert_eq!(b.find(b"\"left 1\\nmid 22\" 4001111\n"), Some(Check::Answer));
    }

    #[test]
    fn the_cache_gives_the_black_list_and_the_redactor_the_same_escaped_reading() {
        let cache = Cache { pages: vec![ESC_PAGE.to_string()], input: ESC_INPUT.into() };
        let text = "f(\"left 1\\nmid 22\")\ng(\"in-1\\nin-2\\nin-3\")\n";
        assert_eq!(cache.blacklist(&[]).find(text.as_bytes()), Some(Check::ExampleBlock));
        assert_eq!(cache.redactor(&[]).redact(text).0, "[puzzle example removed]\n[input removed]\n");
    }

    fn tmp(name: &str) -> PathBuf {
        let p = std::env::temp_dir().join(format!("b62-blacklist-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&p);
        fs::create_dir_all(&p).unwrap();
        p
    }

    #[test]
    fn the_cache_must_hold_a_page_and_the_input() {
        let dir = tmp("cache");
        let missing = |dir: &Path| matches!(Blacklist::read(dir, &[]), Err(Error::Cache(_)));
        assert!(missing(&dir.join("no-such-day")));
        fs::write(dir.join("input.txt"), "a1\nb2\nc3\n").unwrap();
        assert!(missing(&dir));
        fs::write(dir.join("page-part2.html"), PAGE).unwrap();
        let b = Blacklist::read(&dir, &["777".into()]).unwrap();
        assert!(leaks(&b, "x &lt; y\n\nz > 1\n"));
        assert!(leaks(&b, "a1\nb2\nc3\n"));
        assert!(leaks(&b, "777"));
        fs::remove_file(dir.join("page-part2.html")).unwrap();
        fs::write(dir.join("page-part1.html"), PAGE).unwrap();
        assert!(leaks(&Blacklist::read(&dir, &[]).unwrap(), "x &lt; y\n\nz > 1\n"));
        fs::remove_file(dir.join("input.txt")).unwrap();
        assert!(missing(&dir));
    }

    #[test]
    fn a_cached_file_that_does_not_read_fails() {
        let dir = tmp("unreadable");
        fs::create_dir_all(dir.join("page-part1.html")).unwrap();
        fs::write(dir.join("input.txt"), "a1\n").unwrap();
        assert!(matches!(Blacklist::read(&dir, &[]), Err(Error::Io(_))));
    }
}
