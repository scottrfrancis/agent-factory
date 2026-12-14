//! A day's public PR as B-67 widens it (docs/plan.md#publish, ADR-0016):
//! every named line's code and design files, passing or not, the book
//! chapter, the run records without answers and the scoreboard.
//!
//! It keeps the data-diode shape of [`crate::filter`]. The paths are an allow
//! list, all under `2026/day-DD/`: `scoreboard.md`, `book.md`,
//! `records.jsonl`, and for each published line `<rig>/PLAN.md`,
//! `DECISION.md`, `README.md` and its `src/` trees; since B-95, also
//! `2026/scoreboard.md` and the root `README.md`. [`Publication::assemble`]
//! reads and checks all of it in memory and writes nothing, so a refusal
//! leaves nothing behind. Each kind of content has its own gate:
//!
//! * code is never changed: a line whose code fails a check of the
//!   [`Blacklist`](crate::Blacklist) is withheld whole, design files included, and named on
//!   the scoreboard with the check;
//! * markdown is redacted by the [`Redactor`] and must then pass its gate,
//!   [`Redactor::find`], or the publication fails as a leak; on a day with an
//!   accepted answer of under three characters no markdown is published;
//!   since B-98, a line's `README.md` has its link to the day's chapter
//!   pointed at `../book.md` before it is redacted; since B-104, the puzzle
//!   values quoted inline are replaced too, and the scoreboard counts them
//!   on a line of their own;
//! * a record row is published without its `answer` field and, since B-97,
//!   with the answers in its strings replaced by the [`RecordRedactor`]; a
//!   row that still holds an accepted answer, in a key or a number say,
//!   fails the publication as a leak, and the scoreboard counts the answers
//!   replaced;
//! * the scoreboard must hold no accepted answer, as before;
//! * since B-95, the running scorecard's two summaries, `2026/scoreboard.md`
//!   and the public `README.md` with its block replaced, are left out when
//!   either holds an accepted answer of a day it covers, and the day's
//!   scoreboard and the PR body say so ([`Scorecard::summaries`]).

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::ErrorKind;
use std::path::Path;

use serde_json::Value;

use crate::blacklist::{Cache, Check};
use crate::day::{DayRuns, RECORDS_DIR};
use crate::filter::{check_text, code_files, contains_answer, failed_check};
use crate::redact::{Counts, Marker, RecordRedactor, Redactor, redactable};
use crate::scorecard::{SCORECARD_PATH, SCORECARD_WITHHELD, Scorecard};
use crate::{Error, check_day};

/// The design files published from the root of each line's crate.
pub const DESIGN_FILES: [&str; 3] = ["PLAN.md", "DECISION.md", "README.md"];
/// Where the data repo keeps the explainer's chapters, `day-DD.md`.
pub const BOOK_DIR: &str = "2026/book";
/// The scoreboard's line on a day whose markdown is withheld.
pub const MARKDOWN_WITHHELD: &str = "Markdown withheld: an accepted answer is shorter than three characters";

/// A named line left out of the publication, and the check its code failed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Withheld {
    pub rig: String,
    pub check: Check,
}

/// Everything a day's public PR holds, read and checked.
#[derive(Debug, Clone)]
pub struct Publication {
    day: u8,
    files: BTreeMap<String, Vec<u8>>,
    published: Vec<String>,
    withheld: Vec<Withheld>,
    accepted: Vec<String>,
}

impl Publication {
    /// Reads `day` from the data checkout `data_dir`: each line of `lines`
    /// whose crate `2026/rigs/<rig>/day-DD/` exists, the chapter, the records
    /// and the board of `runs`, checked against `runs`' accepted answers and
    /// the puzzle in `cache`; and the summaries of `scorecard`, with the
    /// public repo's `readme`. A `readme` without its block fails.
    pub fn assemble(
        day: u8,
        data_dir: &Path,
        lines: &[String],
        runs: &DayRuns,
        cache: &Cache,
        scorecard: &Scorecard,
        readme: &str,
    ) -> Result<Publication, Error> {
        check_day(day)?;
        let summaries = scorecard.summaries(readme)?;
        let dir = format!("2026/day-{day:02}");
        let accepted = runs.accepted_answers();
        let black = cache.blacklist(&accepted);
        let (records, record_answers, replaced) = records(data_dir, day, &accepted)?;
        let redactor = cache.redactor(&[accepted.clone(), record_answers].concat());
        let markdown = accepted.iter().all(|a| redactable(a));

        let mut out =
            Publication { day, files: BTreeMap::new(), published: Vec::new(), withheld: Vec::new(), accepted };
        let mut counts = Counts::default();
        for rig in lines.iter().collect::<BTreeSet<_>>() {
            if !factory_core::thread::is_rig_name(rig) {
                return Err(Error::InvalidRig(rig.clone()));
            }
            let crate_dir = data_dir.join("2026/rigs").join(rig).join(format!("day-{day:02}"));
            if !exists(&crate_dir)? {
                continue;
            }
            let code = code_files(&crate_dir)?;
            if let Some(check) = failed_check(rig, &code, &black) {
                out.withheld.push(Withheld { rig: rig.clone(), check });
                continue;
            }
            for (rel, bytes) in code {
                out.files.insert(format!("{dir}/{rig}/{rel}"), bytes);
            }
            if markdown {
                for name in DESIGN_FILES {
                    let mut text = read_markdown(&crate_dir.join(name))?;
                    if name == "README.md" {
                        text = text.map(|t| chapter_linked(&t, day));
                    }
                    counts += out.add_markdown(&redactor, text, format!("{dir}/{rig}/{name}"))?;
                }
            }
            out.published.push(rig.clone());
        }
        if markdown {
            let chapter = read_markdown(&data_dir.join(BOOK_DIR).join(format!("day-{day:02}.md")))?;
            counts += out.add_markdown(&redactor, chapter, format!("{dir}/book.md"))?;
        }
        out.files.insert(format!("{dir}/records.jsonl"), records.into_bytes());
        let mut board = scoreboard(runs, &out.withheld, counts, markdown);
        board.push_str(&inline_redactions(counts.inline()));
        board.push_str(&records_redactions(replaced));
        if summaries.is_none() {
            board.push_str(&format!("\n## Scorecard\n\n{SCORECARD_WITHHELD}\n"));
        }
        check_text("the scoreboard", &board, &out.accepted)?;
        out.files.insert(format!("{dir}/scoreboard.md"), board.into_bytes());
        out.files.extend(summaries.into_iter().flatten().map(|(path, text)| (path, text.into_bytes())));
        Ok(out)
    }

    /// Redacts the text of a markdown file, when there is one, into `path`,
    /// and returns the markers written.
    fn add_markdown(&mut self, redactor: &Redactor, text: Option<String>, path: String) -> Result<Counts, Error> {
        let Some(text) = text else { return Ok(Counts::default()) };
        let (text, counts) = redacted(redactor, &path, &text)?;
        self.files.insert(path, text.into_bytes());
        Ok(counts)
    }

    pub fn day(&self) -> u8 {
        self.day
    }

    /// Each published path, relative to the repo, and its contents.
    pub fn files(&self) -> &BTreeMap<String, Vec<u8>> {
        &self.files
    }

    /// The lines published, sorted.
    pub fn published(&self) -> &[String] {
        &self.published
    }

    /// The lines withheld, sorted.
    pub fn withheld(&self) -> &[Withheld] {
        &self.withheld
    }

    /// True when the running scorecard was left out: every publication
    /// [`Publication::assemble`] makes holds `2026/scoreboard.md` unless it
    /// withheld the summaries.
    pub fn scorecard_withheld(&self) -> bool {
        !self.files.contains_key(SCORECARD_PATH)
    }

    /// The day's accepted answers, which the PR's title and body must not hold.
    pub(crate) fn accepted(&self) -> &[String] {
        &self.accepted
    }
}

/// What is at `path`, a link not followed, or `None` when nothing is.
fn metadata(path: &Path) -> Result<Option<fs::Metadata>, Error> {
    match fs::symlink_metadata(path) {
        Ok(meta) => Ok(Some(meta)),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(None),
        Err(e) => Err(Error::Io(format!("{}: {e}", path.display()))),
    }
}

/// True when something is at `path`, a link included.
fn exists(path: &Path) -> Result<bool, Error> {
    metadata(path).map(|m| m.is_some())
}

/// The text of the regular file at `path`, or `None` when there is none.
/// A symlink is not followed, and text that is not UTF-8 is an error.
fn read_markdown(path: &Path) -> Result<Option<String>, Error> {
    if !metadata(path)?.is_some_and(|m| m.is_file()) {
        return Ok(None);
    }
    let bytes = fs::read(path).map_err(|e| Error::Io(format!("reading {}: {e}", path.display())))?;
    String::from_utf8(bytes).map(Some).map_err(|_| Error::Solution(format!("{} is not UTF-8", path.display())))
}

/// `readme` with each markdown link target `../../../book/day-DD.md` of
/// `day`, the chapter's path from a crate on the data repo, replaced by
/// `../book.md`, its path from the line's folder on the public repo (B-98).
/// Only the text between `](` and `)` changes.
fn chapter_linked(readme: &str, day: u8) -> String {
    readme.replace(&format!("](../../../book/day-{day:02}.md)"), "](../book.md)")
}

/// `text` redacted, failing with [`Error::Leak`] when the redactor's gate
/// still finds something in the result. The message names `what` and the
/// rule, never the text.
fn redacted(redactor: &Redactor, what: &str, text: &str) -> Result<(String, Counts), Error> {
    let (out, counts) = redactor.redact(text);
    match redactor.find(&out) {
        None => Ok((out, counts)),
        Some(m) => Err(Error::Leak(format!("{what} still holds what {} stands for after redaction", m.text()))),
    }
}

/// `records.jsonl`: every row of the day's record files, `day-DD-*.jsonl`
/// under [`RECORDS_DIR`], files in byte order of their names and rows in
/// file order, each without its `answer` field and with the answers in its
/// text replaced by the [`RecordRedactor`] (B-97); the answers taken out;
/// and the number of answers replaced. Every row's answer is known before
/// any row is redacted. A row that is not a JSON object is an error, and an
/// accepted answer left anywhere in the redacted rows is a leak.
fn records(data_dir: &Path, day: u8, accepted: &[String]) -> Result<(String, Vec<String>, u32), Error> {
    let dir = data_dir.join(RECORDS_DIR);
    let prefix = format!("day-{day:02}-");
    let mut names = Vec::new();
    if dir.is_dir() {
        for entry in fs::read_dir(&dir).map_err(|e| Error::Io(format!("listing {}: {e}", dir.display())))? {
            let entry = entry.map_err(|e| Error::Io(format!("listing {}: {e}", dir.display())))?;
            let Ok(name) = entry.file_name().into_string() else { continue };
            let file = entry.file_type().is_ok_and(|t| t.is_file());
            if file && name.starts_with(&prefix) && name.ends_with(".jsonl") {
                names.push(name);
            }
        }
    }
    names.sort();
    let mut rows = Vec::new();
    let mut answers = Vec::new();
    for name in names {
        let path = dir.join(&name);
        let text = fs::read_to_string(&path).map_err(|e| Error::Io(format!("reading {}: {e}", path.display())))?;
        for (n, line) in text.lines().enumerate().filter(|(_, l)| !l.trim().is_empty()) {
            let bad = |why: String| {
                Error::Record(factory_core::Error::RunRecord(format!("{} line {}: {why}", path.display(), n + 1)))
            };
            let Value::Object(mut row) = serde_json::from_str(line).map_err(|e| bad(e.to_string()))? else {
                return Err(bad("not a JSON object".into()));
            };
            match row.remove("answer") {
                Some(Value::String(a)) => answers.push(a),
                Some(Value::Number(a)) => answers.push(a.to_string()),
                _ => {}
            }
            rows.push(Value::Object(row));
        }
    }
    let redactor = RecordRedactor::new(accepted, &answers);
    let mut out = String::new();
    let mut replaced = 0;
    for mut row in rows {
        replaced += redactor.redact(&mut row);
        out.push_str(&row.to_string());
        out.push('\n');
    }
    if contains_answer(out.as_bytes(), accepted) {
        return Err(Error::Leak("an accepted answer appears in records.jsonl".into()));
    }
    Ok((out, answers, replaced))
}

/// The scoreboard's line, after the markers' counts in its `## Redactions`
/// section, with the number of puzzle values quoted inline that the day's
/// markdown had `replaced` (B-104). The `[puzzle example removed]` line
/// above it does not count them.
fn inline_redactions(replaced: u32) -> String {
    format!("- {} inline: {replaced}\n", Marker::Example.text())
}

/// The scoreboard's line, at the end of its `## Redactions` section, with
/// the number of answers `replaced` in `records.jsonl`.
fn records_redactions(replaced: u32) -> String {
    format!("- {} in records.jsonl: {replaced}\n", Marker::Answer.text())
}

/// The public scoreboard: the board of `runs` without answers, then a
/// section naming each withheld line and its check, and one counting each
/// marker written into the day's markdown.
fn scoreboard(runs: &DayRuns, withheld: &[Withheld], counts: Counts, markdown: bool) -> String {
    let mut out = runs.render(false);
    out.push_str("\n## Withheld lines\n\n");
    if withheld.is_empty() {
        out.push_str("- none\n");
    }
    for w in withheld {
        out.push_str(&format!("- {}: {}\n", w.rig, w.check.name()));
    }
    out.push_str("\n## Redactions\n\n");
    if !markdown {
        out.push_str(&format!("{MARKDOWN_WITHHELD}\n\n"));
    }
    for m in Marker::ALL {
        out.push_str(&format!("- {}: {}\n", m.text(), counts.get(m)));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::day::{RecordName, Row};

    fn tmp(name: &str) -> std::path::PathBuf {
        let p = std::env::temp_dir().join(format!("b67-publication-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&p);
        fs::create_dir_all(p.join(RECORDS_DIR)).unwrap();
        p
    }

    fn put(dir: &Path, name: &str, text: &str) {
        fs::write(dir.join(RECORDS_DIR).join(name), text).unwrap();
    }

    #[test]
    fn records_hold_every_row_of_the_day_in_name_order_without_answers() {
        let d = tmp("rows");
        put(&d, "day-05-part-2-i12-rig-a-r1.jsonl", "{\"answer\":\"222\",\"z\":1,\"a\":[1,{\"answer\":0}]}\n");
        put(
            &d,
            "day-05-part-1-i11-rig-b-r1.jsonl",
            "{\"answer\":333,\"role\":\"solver\"}\n\n{\"answer\":null,\"role\":\"validator\"}\n",
        );
        put(&d, "day-05-explainer.jsonl", "{\"note\":\"kept\"}\n");
        put(&d, "day-04-part-1-i1-rig-a-r1.jsonl", "{\"answer\":\"444\"}\n");
        put(&d, "day-05-part-1-i11-rig-a-r1.json", "{\"answer\":\"555\"}\n");
        fs::create_dir_all(d.join(RECORDS_DIR).join("day-05-dir.jsonl")).unwrap();
        let (text, answers, _) = records(&d, 5, &["111".into()]).unwrap();
        assert_eq!(
            text,
            "{\"note\":\"kept\"}\n{\"role\":\"solver\"}\n{\"role\":\"validator\"}\n{\"a\":[1,{\"answer\":0}],\"z\":1}\n"
        );
        assert_eq!(answers, ["333", "222"]);
        let none = std::env::temp_dir().join(format!("b67-publication-{}-none", std::process::id()));
        let (text, answers, _) = records(&none, 5, &[]).unwrap();
        assert_eq!((text, answers), (String::new(), Vec::new()));
    }

    #[test]
    fn a_row_holding_an_accepted_answer_outside_answer_is_a_leak_and_a_bad_row_an_error() {
        let d = tmp("leak");
        put(&d, "day-05-part-1-i11-rig-a-r1.jsonl", "{\"answer\":\"111\",\"verdict\":\"pass\"}\n");
        assert!(records(&d, 5, &["111".into()]).is_ok());
        // B-97 replaces an answer in a row's text, so the leak case is in a number.
        put(&d, "day-05-part-1-i11-rig-a-r1.jsonl", "{\"answer\":\"111\",\"wall_seconds\":9111}\n");
        assert!(records(&d, 5, &["222".into()]).is_ok());
        let Err(Error::Leak(m)) = records(&d, 5, &["111".into()]) else { panic!("no leak") };
        assert!(!m.contains("111"), "{m}");
        for bad in ["{}\n\n[1]\n", "{}\n\n{\"a\":\n"] {
            put(&d, "day-05-part-1-i11-rig-a-r1.jsonl", bad);
            let e = records(&d, 5, &[]).unwrap_err();
            assert!(matches!(e, Error::Record(_)) && e.to_string().contains("r1.jsonl line 3:"), "{bad:?}: {e}");
        }
    }

    #[test]
    fn records_replace_the_answers_in_their_text_with_every_rows_answers_known_first() {
        let d = tmp("redact");
        // The wrong answer is in the later file, and replaced in the earlier one.
        let first = "day-05-part-1-i11-rig-a-r1.jsonl";
        put(&d, first, "{\"answer\":\"111222\",\"n\":111222,\"notes\":[\"x111222 or 9003003\"]}\n");
        put(&d, "day-05-part-2-i12-rig-a-r1.jsonl", "{\"answer\":\"9003003\",\"verdict\":\"printed 111222\"}\n");
        let Err(Error::Leak(_)) = records(&d, 5, &["111222".into()]) else { panic!("no leak") };
        put(&d, first, "{\"answer\":\"111222\",\"n\":5,\"notes\":[\"x111222 or 9003003\"]}\n");
        let (text, answers, replaced) = records(&d, 5, &["111222".into()]).unwrap();
        assert_eq!(text, "{\"n\":5,\"notes\":[\"x[answer] or [answer]\"]}\n{\"verdict\":\"printed [answer]\"}\n");
        assert_eq!(answers, ["111222", "9003003"]);
        assert_eq!(replaced, 3);
    }

    #[test]
    fn the_scoreboards_line_for_inline_values_counts_them_zero_included() {
        assert_eq!(inline_redactions(0), "- [puzzle example removed] inline: 0\n");
        assert_eq!(inline_redactions(3), "- [puzzle example removed] inline: 3\n");
    }

    #[test]
    fn the_scoreboards_line_for_records_counts_the_answers_replaced_zero_included() {
        assert_eq!(records_redactions(0), "- [answer] in records.jsonl: 0\n");
        assert_eq!(records_redactions(3), "- [answer] in records.jsonl: 3\n");
    }

    fn runs() -> DayRuns {
        let name = RecordName { day: 5, part: 1, issue: 1, run: 1, rig: "rig-a".into() };
        DayRuns::new(5, vec![(name, Row::default())], [Some("111".into()), None])
    }

    #[test]
    fn the_scoreboard_names_withheld_lines_and_counts_each_marker() {
        let board = scoreboard(&runs(), &[], Counts::default(), true);
        let tail = "\n## Withheld lines\n\n- none\n\n## Redactions\n\n\
                    - [answer]: 0\n- [puzzle example removed]: 0\n- [input removed]: 0\n- [puzzle text removed]: 0\n";
        assert_eq!(board, format!("{}{tail}", runs().render(false)));
        let mut counts = Redactor::new(&["111".into()], &[], "").redact("111 111\n").1;
        counts += Redactor::new(&["111".into()], &[], "").redact("111\n").1;
        let withheld = [
            Withheld { rig: "rig-b".into(), check: Check::ExampleBlock },
            Withheld { rig: "rig-c".into(), check: Check::Answer },
        ];
        let board = scoreboard(&runs(), &withheld, counts, false);
        assert!(
            board.ends_with(
                "\n## Withheld lines\n\n- rig-b: example-block\n- rig-c: answer\n\n## Redactions\n\n\
             Markdown withheld: an accepted answer is shorter than three characters\n\n\
             - [answer]: 3\n- [puzzle example removed]: 0\n- [input removed]: 0\n- [puzzle text removed]: 0\n"
            ),
            "{board}"
        );
    }

    #[test]
    fn markdown_that_still_fails_the_gate_after_redaction_is_a_leak_naming_the_file() {
        let odd = Redactor::new(&["answer".into()], &[], "");
        let Err(Error::Leak(m)) = redacted(&odd, "2026/day-05/rig-a/PLAN.md", "an answer\n") else { panic!("no leak") };
        assert!(m.contains("2026/day-05/rig-a/PLAN.md") && m.contains("[answer]"), "{m}");
        let r = Redactor::new(&["111".into()], &[], "");
        assert_eq!(redacted(&r, "x", "got 111\n").unwrap().0, "got [answer]\n");
    }

    struct FakeRepo(std::sync::Mutex<Vec<String>>);

    impl crate::PublicRepo for FakeRepo {
        fn pr_exists(&self, _: &str) -> Result<bool, Error> {
            Ok(false)
        }
        fn open_pr(&self, _: &str, _: &str, body: &str, _: &Path) -> Result<(), Error> {
            self.0.lock().unwrap().push(body.to_string());
            Ok(())
        }
    }

    #[test]
    fn the_prs_body_names_the_published_and_withheld_lines_and_the_pr_holds_no_accepted_answer() {
        let d = tmp("pr");
        let config = crate::Config::new(d.join("stage"), d.join("stop"));
        let mut p = Publication {
            day: 5,
            files: BTreeMap::from([("2026/day-05/rig-a/src/main.rs".to_string(), b"fn main() {}\n".to_vec())]),
            published: vec!["rig-a".into()],
            withheld: vec![Withheld { rig: "rig-b".into(), check: Check::InputRun }],
            accepted: vec!["7001234".into()],
        };
        let repo = FakeRepo(Default::default());
        let now = crate::day_over_at(5);
        assert_eq!(crate::run_publication(&repo, &config, now, &p).unwrap(), crate::Outcome::Opened);
        let body = repo.0.lock().unwrap()[0].clone();
        assert!(body.contains("Rigs: rig-a\n") && body.contains("Withheld: rig-b (input-run)\n"), "{body}");
        p.files.insert("2026/day-05/rig-a/d7001234/src/main.rs".into(), Vec::new());
        assert!(matches!(crate::run_publication(&repo, &config, now, &p), Err(Error::Leak(_))));
        assert_eq!(repo.0.lock().unwrap().len(), 1);
    }

    #[test]
    fn a_readmes_link_to_the_days_chapter_points_at_book_md_and_nothing_else_changes() {
        let text = "[ch](../../../book/day-05.md) [x](../../../book/day-05.md)\r\n\
                    `../../../book/day-05.md` [d4](../../../book/day-04.md) [d15](../../../book/day-15.md)";
        assert_eq!(
            chapter_linked(text, 5),
            "[ch](../book.md) [x](../book.md)\r\n\
             `../../../book/day-05.md` [d4](../../../book/day-04.md) [d15](../../../book/day-15.md)"
        );
        assert_eq!(chapter_linked("[d4](../../../book/day-04.md)", 4), "[d4](../book.md)");
        assert_eq!(chapter_linked("[d15](../../../book/day-15.md)", 15), "[d15](../book.md)");
        assert_eq!(chapter_linked("no link\n", 5), "no link\n");
    }

    #[test]
    fn markdown_is_read_only_from_a_regular_utf8_file() {
        let d = tmp("md");
        let f = d.join("PLAN.md");
        assert_eq!(read_markdown(&f).unwrap(), None);
        assert!(!exists(&f).unwrap());
        fs::write(d.join("FILE"), "x").unwrap();
        assert!(matches!(exists(&d.join("FILE").join("under")), Err(Error::Io(_))));
        std::os::unix::fs::symlink(d.join("nowhere"), d.join("DANGLING.md")).unwrap();
        assert!(exists(&d.join("DANGLING.md")).unwrap());
        assert_eq!(read_markdown(&d.join("DANGLING.md")).unwrap(), None);
        fs::write(&f, "plan\n").unwrap();
        assert_eq!(read_markdown(&f).unwrap(), Some("plan\n".into()));
        std::os::unix::fs::symlink(&f, d.join("LINK.md")).unwrap();
        assert_eq!(read_markdown(&d.join("LINK.md")).unwrap(), None);
        assert_eq!(read_markdown(&d.join(RECORDS_DIR)).unwrap(), None);
        fs::write(&f, b"caf\xe9\n").unwrap();
        assert!(matches!(read_markdown(&f), Err(Error::Solution(_))));
    }
}
