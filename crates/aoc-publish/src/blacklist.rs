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

use std::fs;
use std::io::ErrorKind;
use std::path::Path;

use crate::Error;
use crate::filter::check_bytes;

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
        let mut pages = Vec::new();
        for name in ["page-part1.html", "page-part2.html"] {
            pages.extend(read_cached(&cache_dir.join(name))?);
        }
        if pages.is_empty() {
            return Err(Error::Cache(format!("no cached page in {}", cache_dir.display())));
        }
        let input = read_cached(&cache_dir.join("input.txt"))?
            .ok_or_else(|| Error::Cache(format!("no cached input in {}", cache_dir.display())))?;
        let pages: Vec<&str> = pages.iter().map(String::as_str).collect();
        Ok(Blacklist::new(answers, &pages, &input))
    }

    /// Fails with [`Error::Leak`] when `bytes` hold an accepted answer, an
    /// example block or a run of the input. The message names `what`, never
    /// what leaked.
    pub(crate) fn check(&self, what: &str, bytes: &[u8]) -> Result<(), Error> {
        check_bytes(what, bytes, &self.answers)?;
        let text = String::from_utf8_lossy(bytes);
        let lines: Vec<&str> = text.lines().collect();
        if self.examples.iter().any(|block| holds(&lines, block)) {
            return Err(Error::Leak(format!("an example block of the puzzle appears in {what}")));
        }
        let mut runs = self.input.windows(INPUT_RUN).filter(|run| run.iter().all(|l| !l.is_empty()));
        if runs.any(|run| holds(&lines, run)) {
            return Err(Error::Leak(format!("a run of the puzzle input appears in {what}")));
        }
        Ok(())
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
fn example_blocks(html: &str) -> Vec<Vec<String>> {
    let mut blocks = Vec::new();
    let mut rest = html;
    while let Some(open) = rest.find(BLOCK_OPEN) {
        let body = &rest[open + BLOCK_OPEN.len()..];
        let end = body.find(BLOCK_CLOSE).unwrap_or(body.len());
        let text = decode(&untag(&body[..end]));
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
fn untag(html: &str) -> String {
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
fn decode(text: &str) -> String {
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
