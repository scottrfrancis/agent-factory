//! Acceptance tests for B-34 (docs/plan.md#explainer): one seat reads every rig's line on a part
//! and writes a decision record per rig and the day's textbook chapter; the controller checks
//! the pointers and the coverage.
//!
//! The spec names no function, so these tests fix a module, `controller::explainer`, with:
//!
//! - `enum LineState { Running, Passed, Failed }` and
//!   `due(lines: &[LineState], already_started: bool) -> bool`: true once every rig's line on the
//!   part has ended, passing or failing, never while one runs, never twice for a part, and never
//!   for an empty list. It takes no gate or result-comment state, so it never delays a submission.
//! - `KEY_ENV: &str` = `"LITELLM_KEY_EXPLAINER"`.
//! - `prompt(day: u8, part: u8, rigs: &[&str]) -> String`: the explainer's prompt. A rig's crate is
//!   `2026/rigs/<rig>/day-NN`, and the prompt names its `TRANSCRIPT.md`, `PLAN.md` and
//!   `DECISION.md` there.
//! - `check_pointers(root: &Path, year: u16, day: u8, rigs: &[&str]) -> Vec<String>` and
//!   `check_coverage(root: &Path, year: u16, day: u8, part: u8, rigs: &[&str]) -> Vec<String>`:
//!   `root` is the data repo checkout, holding `<year>/rigs/<rig>/day-NN/` (with `DECISION.md`,
//!   `TRANSCRIPT.md`, sources) and `<year>/book/day-NN.md`. An empty vector is a pass; each
//!   problem is a line naming the offending pointer, link or missing item.
//!   Pointers in a decision record are written in backticks: `` `T42` `` (an entry of that rig's
//!   transcript, an entry being a line that begins with `T<n>` after optional `#`, `*`, `[` and
//!   spaces) and `` `src/main.rs:12` `` (a line of a file in the crate, 1-based). Links are
//!   Markdown links with a relative target (external `http` links and `#anchors` are not checked;
//!   a `#fragment` after a path is dropped). Required decision-record headings, any level, are
//!   `Cues`, `Design decisions`, `Alternatives`, `Departures`, `Tests and self-test` and `Limits`,
//!   and front matter keys `principle`, `category` and `catalog_version`. The chapter holds a
//!   heading `Part N` (any level) for each part up to `part`, each with at least two
//!   ```` ```mermaid ```` blocks before the next `Part` heading.
//! - `row_fields(decision: &str, part: u8, pointers_ok: bool, coverage_ok: bool) ->
//!   serde_json::Map<String, Value>`: keys `decision_principle`, `decision_category`,
//!   `decision_pointers_ok`, `decision_coverage_ok`, and for part 2 `decision_principle_part2` and
//!   `decision_category_part2`, read from the decision record's front matter (`principle`,
//!   `category`, `principle_part2`, `category_part2`), apart from the `PLAN.md` keys.
//! - `add_to_toc(toc: &str, day: u8, title: &str, categories: &[&str]) -> String`: the table of
//!   contents with `day-NN.md` listed once by day and once under a heading naming each category;
//!   adding the same day twice changes nothing.
//! - `publish_paths(year: u16, day: u8, rigs: &[&str]) -> Vec<String>`: the paths, relative to the
//!   data repo root, pushed to `main`: per rig `DECISION.md` and `README.md` in its crate, then
//!   the chapter and `<year>/book/README.md`.
//! - `crate_readme(rig: &str, day: u8) -> String`: links to `DECISION.md` and, by a relative path,
//!   to `2026/book/day-NN.md`.
//!
//! Standard library, `serde_json` and `controller` only.

use std::fs;
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

use controller::explainer::{
    KEY_ENV, LineState, add_to_toc, check_coverage, check_pointers, crate_readme, due, prompt, publish_paths, row_fields,
};
use serde_json::Value;

static N: AtomicUsize = AtomicUsize::new(0);

fn tmp() -> PathBuf {
    let p = std::env::temp_dir().join(format!("b34-{}-{}", std::process::id(), N.fetch_add(1, Ordering::SeqCst)));
    let _ = fs::remove_dir_all(&p);
    fs::create_dir_all(&p).unwrap();
    p
}

fn write(root: &Path, rel: &str, text: &str) {
    let p = root.join(rel);
    fs::create_dir_all(p.parent().unwrap()).unwrap();
    fs::write(p, text).unwrap();
}

const RIGS: [&str; 2] = ["alpha", "beta"];

fn crate_dir(rig: &str) -> String {
    format!("2026/rigs/{rig}/day-03")
}

fn decision(extra: &str, skip: Option<&str>) -> String {
    let mut s = String::from(
        "---\nprinciple: \"bottom-k selection\"\ncategory: sorting and selection\ncatalog_version: 1\n---\n\n# Decision record\n",
    );
    for h in ["Design problem", "Cues", "Design decisions", "Alternatives", "Departures", "Tests and self-test", "Limits"] {
        if Some(h) == skip {
            continue;
        }
        s.push_str(&format!("\n## {h}\n\nThe rig read the text (`T2`) and built a heap (`src/main.rs:2`). {extra}\n"));
    }
    s
}

const TRANSCRIPT: &str = "# Transcript\n\nT1 text\n> hello\n\nT2 call Write PLAN.md\n\nT3 result\n> ok\n";
const SOURCE: &str = "fn main() {\n    let x = 1;\n    println!(\"{x}\");\n}\n";

fn mermaid(n: usize) -> String {
    (0..n).map(|i| format!("```mermaid\nflowchart TD\n  A{i} --> B{i}\n```\n\n")).collect()
}

fn chapter(part1_diagrams: usize, link: &str) -> String {
    format!(
        "# Day 3\n\n## Part 1\n\n### The design problem\n\nSelection. See [the contents](README.md) and [day 2]({link}).\n\n{}### How the rigs differ\n\nThey differ.\n\n",
        mermaid(part1_diagrams)
    )
}

fn good_repo() -> PathBuf {
    let root = tmp();
    for rig in RIGS {
        let d = crate_dir(&rig);
        write(&root, &format!("{d}/DECISION.md"), &decision("", None));
        write(&root, &format!("{d}/TRANSCRIPT.md"), TRANSCRIPT);
        write(&root, &format!("{d}/src/main.rs"), SOURCE);
    }
    write(&root, "2026/book/README.md", "# Book\n");
    write(&root, "2026/book/day-02.md", "# Day 2\n");
    write(&root, "2026/book/day-03.md", &chapter(2, "day-02.md"));
    root
}

fn any(problems: &[String], needle: &str) -> bool {
    problems.iter().any(|p| p.contains(needle))
}

// ---- when the explainer starts ------------------------------------------------------------

#[test]
fn starts_once_every_line_has_ended_passing_or_failing() {
    use LineState::*;
    assert!(due(&[Passed, Passed, Passed], false));
    assert!(due(&[Passed, Failed, Failed], false));
    assert!(due(&[Failed], false));
}

#[test]
fn never_while_a_line_runs() {
    use LineState::*;
    assert!(!due(&[Passed, Running, Failed], false));
    assert!(!due(&[Running], false));
    assert!(!due(&[], false), "no rigs, no part to explain");
}

#[test]
fn once_per_part() {
    use LineState::*;
    assert!(!due(&[Passed, Failed], true));
}

#[test]
fn the_explainer_has_its_own_key() {
    assert_eq!(KEY_ENV, "LITELLM_KEY_EXPLAINER");
}

// ---- the prompt ---------------------------------------------------------------------------

#[test]
fn the_prompt_names_every_rigs_evidence_files() {
    let p = prompt(3, 1, &["alpha", "beta", "gamma"]);
    for rig in ["alpha", "beta", "gamma"] {
        for f in ["TRANSCRIPT.md", "PLAN.md", "DECISION.md"] {
            assert!(p.contains(&format!("2026/rigs/{rig}/day-03/{f}")), "{rig} {f} missing from:\n{p}");
        }
    }
    assert!(p.contains("2026/book/day-03.md"));
}

#[test]
fn the_prompt_asks_for_each_part_of_the_text() {
    let p = prompt(3, 2, &["alpha", "beta"]).to_lowercase();
    for want in [
        "decision record",
        "principle",
        "worked example",
        "side by side",
        "cross-reference",
        "mermaid",
        "diagram",
        "part 2",
        "pointer",
    ] {
        assert!(p.contains(want), "the prompt never says {want:?}");
    }
}

// ---- the pointer check --------------------------------------------------------------------

#[test]
fn resolving_pointers_pass() {
    let root = good_repo();
    assert_eq!(check_pointers(&root, 2026, 3, &RIGS), Vec::<String>::new());
}

#[test]
fn a_missing_transcript_entry_fails() {
    let root = good_repo();
    write(&root, &format!("{}/DECISION.md", crate_dir("beta")), &decision("It also chose a trie (`T99`).", None));
    let problems = check_pointers(&root, 2026, 3, &RIGS);
    assert!(any(&problems, "T99"), "{problems:?}");
    assert!(!any(&problems, "alpha"), "the clean rig is not blamed: {problems:?}");
}

#[test]
fn a_transcript_entry_of_another_rig_does_not_count() {
    let root = good_repo();
    write(&root, &format!("{}/TRANSCRIPT.md", crate_dir("alpha")), &format!("{TRANSCRIPT}\nT4 text\n"));
    write(&root, &format!("{}/DECISION.md", crate_dir("beta")), &decision("See `T4`.", None));
    assert!(any(&check_pointers(&root, 2026, 3, &RIGS), "T4"));
}

#[test]
fn a_missing_line_fails() {
    let root = good_repo();
    write(&root, &format!("{}/DECISION.md", crate_dir("alpha")), &decision("See `src/main.rs:999`.", None));
    assert!(any(&check_pointers(&root, 2026, 3, &RIGS), "src/main.rs:999"));
}

#[test]
fn a_line_of_a_missing_file_fails() {
    let root = good_repo();
    write(&root, &format!("{}/DECISION.md", crate_dir("alpha")), &decision("See `src/heap.rs:1`.", None));
    assert!(any(&check_pointers(&root, 2026, 3, &RIGS), "src/heap.rs:1"));
}

#[test]
fn the_last_line_of_a_file_resolves() {
    let root = good_repo();
    write(&root, &format!("{}/DECISION.md", crate_dir("alpha")), &decision("See `src/main.rs:4`.", None));
    assert_eq!(check_pointers(&root, 2026, 3, &RIGS), Vec::<String>::new());
}

#[test]
fn a_chapter_with_a_broken_link_fails() {
    let root = good_repo();
    write(&root, "2026/book/day-03.md", &chapter(2, "day-01.md"));
    let problems = check_pointers(&root, 2026, 3, &RIGS);
    assert!(any(&problems, "day-01.md"), "{problems:?}");
}

#[test]
fn external_links_and_anchors_are_not_checked() {
    let root = good_repo();
    let text = format!("{}\n[a](https://example.com/x) [b](#part-1) [c](day-02.md#top)\n", chapter(2, "day-02.md"));
    write(&root, "2026/book/day-03.md", &text);
    assert_eq!(check_pointers(&root, 2026, 3, &RIGS), Vec::<String>::new());
}

#[test]
fn a_missing_decision_record_fails_the_pointer_check() {
    let root = good_repo();
    fs::remove_file(root.join(format!("{}/DECISION.md", crate_dir("beta")))).unwrap();
    assert!(any(&check_pointers(&root, 2026, 3, &RIGS), "beta"));
}

// ---- the coverage check -------------------------------------------------------------------

#[test]
fn a_complete_part_passes_coverage() {
    let root = good_repo();
    assert_eq!(check_coverage(&root, 2026, 3, 1, &RIGS), Vec::<String>::new());
}

#[test]
fn a_record_missing_a_section_fails_coverage() {
    for h in ["Cues", "Design decisions", "Alternatives", "Departures", "Tests and self-test", "Limits"] {
        let root = good_repo();
        write(&root, &format!("{}/DECISION.md", crate_dir("alpha")), &decision("", Some(h)));
        let problems = check_coverage(&root, 2026, 3, 1, &RIGS);
        assert!(any(&problems, h), "missing {h:?} not reported: {problems:?}");
    }
}

#[test]
fn a_record_missing_a_front_matter_field_fails_coverage() {
    for field in ["principle", "category", "catalog_version"] {
        let root = good_repo();
        let text: String = decision("", None)
            .lines()
            .filter(|l| !l.starts_with(&format!("{field}:")))
            .map(|l| format!("{l}\n"))
            .collect();
        write(&root, &format!("{}/DECISION.md", crate_dir("beta")), &text);
        assert!(any(&check_coverage(&root, 2026, 3, 1, &RIGS), field), "{field}");
    }
}

#[test]
fn a_part_with_fewer_than_two_diagrams_fails_coverage() {
    for n in [0, 1] {
        let root = good_repo();
        write(&root, "2026/book/day-03.md", &chapter(n, "day-02.md"));
        let problems = check_coverage(&root, 2026, 3, 1, &RIGS);
        assert!(any(&problems, "Part 1") || any(&problems, "mermaid"), "{n} diagrams: {problems:?}");
    }
}

#[test]
fn part_two_needs_its_own_section_and_diagrams() {
    let root = good_repo();
    assert!(!check_coverage(&root, 2026, 3, 2, &RIGS).is_empty(), "no Part 2 section yet");
    let two = format!("{}## Part 2\n\n### The design problem\n\nExtended.\n\n{}### How the rigs differ\n\nThey differ.\n", chapter(2, "day-02.md"), mermaid(1));
    write(&root, "2026/book/day-03.md", &two);
    assert!(!check_coverage(&root, 2026, 3, 2, &RIGS).is_empty(), "one diagram in part 2");
    let ok = format!("{}## Part 2\n\n### The design problem\n\nExtended.\n\n{}### How the rigs differ\n\nThey differ.\n", chapter(2, "day-02.md"), mermaid(2));
    write(&root, "2026/book/day-03.md", &ok);
    assert_eq!(check_coverage(&root, 2026, 3, 2, &RIGS), Vec::<String>::new());
}

#[test]
fn diagrams_of_part_two_do_not_make_up_part_one() {
    let root = good_repo();
    let text = format!("{}## Part 2\n\n### The design problem\n\nExtended.\n\n{}### How the rigs differ\n\nThey differ.\n", chapter(1, "day-02.md"), mermaid(3));
    write(&root, "2026/book/day-03.md", &text);
    assert!(!check_coverage(&root, 2026, 3, 2, &RIGS).is_empty());
}

// ---- the record row -----------------------------------------------------------------------

#[test]
fn the_row_holds_both_results_and_both_principles() {
    let text = decision("", None).replace(
        "catalog_version: 1\n",
        "catalog_version: 1\nprinciple_part2: \"memoised recursion\"\ncategory_part2: dynamic programming\n",
    );
    let m = row_fields(&text, 2, true, false);
    assert_eq!(m["decision_principle"], "bottom-k selection");
    assert_eq!(m["decision_category"], "sorting and selection");
    assert_eq!(m["decision_principle_part2"], "memoised recursion");
    assert_eq!(m["decision_category_part2"], "dynamic programming");
    assert_eq!(m["decision_pointers_ok"], Value::Bool(true));
    assert_eq!(m["decision_coverage_ok"], Value::Bool(false));
}

#[test]
fn a_part_one_row_has_no_part_two_keys() {
    let m = row_fields(&decision("", None), 1, true, true);
    assert!(!m.contains_key("decision_principle_part2"));
    assert!(!m.contains_key("decision_category_part2"));
    assert!(!m.contains_key("principle"), "the rig's own keys come from PLAN.md, not here");
}

// ---- the table of contents ----------------------------------------------------------------

#[test]
fn the_table_of_contents_gains_the_day_under_its_category() {
    let toc = add_to_toc("# Book\n", 3, "Choosing the smallest", &["sorting and selection"]);
    assert!(toc.contains("[Day 3") || toc.contains("Choosing the smallest"));
    assert!(toc.matches("day-03.md").count() >= 2, "once by day, once by category:\n{toc}");
    let lines: Vec<&str> = toc.lines().collect();
    let h = lines
        .iter()
        .position(|l| l.starts_with('#') && l.to_lowercase().contains("sorting and selection"))
        .expect("a category heading");
    let next = lines[h + 1..].iter().position(|l| l.starts_with('#')).map_or(lines.len(), |i| h + 1 + i);
    assert!(lines[h + 1..next].iter().any(|l| l.contains("day-03.md")), "{toc}");
}

#[test]
fn a_second_day_joins_its_category_and_the_first_stays() {
    let one = add_to_toc("# Book\n", 3, "Choosing the smallest", &["sorting and selection"]);
    let two = add_to_toc(&one, 5, "Counting paths", &["sorting and selection", "graph search"]);
    assert!(two.contains("day-03.md") && two.matches("day-05.md").count() >= 3, "{two}");
    assert!(two.to_lowercase().contains("graph search"));
}

#[test]
fn adding_a_day_twice_changes_nothing() {
    let once = add_to_toc("# Book\n", 3, "Choosing the smallest", &["sorting and selection"]);
    assert_eq!(add_to_toc(&once, 3, "Choosing the smallest", &["sorting and selection"]), once);
}

// ---- what is pushed -----------------------------------------------------------------------

#[test]
fn the_files_pushed_to_main() {
    let paths = publish_paths(2026, 3, &RIGS);
    for want in [
        "2026/rigs/alpha/day-03/DECISION.md",
        "2026/rigs/alpha/day-03/README.md",
        "2026/rigs/beta/day-03/DECISION.md",
        "2026/rigs/beta/day-03/README.md",
        "2026/book/day-03.md",
        "2026/book/README.md",
    ] {
        assert!(paths.iter().any(|p| p == want), "{want} not pushed: {paths:?}");
    }
    assert_eq!(paths.len(), 6);
}

#[test]
fn the_crate_readme_links_to_the_record_and_the_chapter() {
    let text = crate_readme("alpha", 3);
    assert!(text.contains("](DECISION.md)") || text.contains("](./DECISION.md)"), "{text}");
    // Resolve the chapter link from the crate directory and check it lands on the chapter.
    let target = text
        .split("](")
        .skip(1)
        .filter_map(|s| s.split(')').next())
        .map(|t| t.split('#').next().unwrap())
        .find(|t| t.ends_with("day-03.md"))
        .expect("a link to the chapter");
    let mut at: Vec<String> = vec!["2026".into(), "rigs".into(), "alpha".into(), "day-03".into()];
    for c in Path::new(target).components() {
        match c {
            Component::ParentDir => {
                at.pop();
            }
            Component::Normal(s) => at.push(s.to_string_lossy().into_owned()),
            _ => {}
        }
    }
    assert_eq!(at.join("/"), "2026/book/day-03.md");
}
