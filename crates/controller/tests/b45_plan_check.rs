//! Acceptance tests for B-45 (docs/plan.md#explainer): the explainer checks each rig's work
//! against its plan, and the controller reads the counts into each rig's row and the chapter.
//!
//! The spec names no function beyond the existing `controller::explainer` module, so these tests
//! fix these additions to it:
//!
//! - `prompt(day, part, rigs)` also asks for the `Plan check`: it opens the decision record, reads
//!   `PLAN.md` first, goes section by section (`Approach`, `Input`, `Data structures`, `Algorithm`,
//!   `Edge cases`) marking each `followed`, `departed` or `not done`, with pointers to the plan
//!   (`PLAN.md:12`) and the code (`day01/src/main.rs:30`); lists the planned tests as found or not
//!   found and the tests added; sets reported departures beside unreported ones; and lists gaps.
//! - `REQUIRED_SECTIONS` gains `Plan check`, so `check_coverage` fails a decision record without a
//!   heading `Plan check` (any level) and names it.
//! - The plan check's layout in a decision record: a heading `Plan check`, then sub-headings (any
//!   level, matched case-insensitively) `Sections`, `Planned tests`, `Added tests`, `Departures`
//!   and `Gaps`, each followed by `- ` bullets until the next heading. A `Sections` bullet is
//!   `followed` or `departed` or `not done` by the words it holds ("not done" wins). A `Planned
//!   tests` bullet is `not found` if it holds those words, else found. Every `Added tests` and
//!   `Gaps` bullet counts. A `Departures` bullet is unreported if it begins (after `- `, ignoring
//!   case) with `unreported`, else reported.
//! - `plan_check_fields(decision: &str) -> serde_json::Map<String, Value>`: integer keys
//!   `plan_sections_followed`, `plan_sections_departed`, `plan_tests_found`, `plan_tests_added`,
//!   `plan_unreported_departures`, `plan_gaps`.
//! - `plan_check_table(rigs: &[(&str, &str)]) -> String`: from `(rig, decision record text)` pairs,
//!   a Markdown table with a header row and one row per rig, each row a line starting with `|`
//!   whose cells are the rig's name then the six counts in the order above.
//!
//! Standard library, `serde_json` and `controller` only.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

use controller::explainer::{REQUIRED_SECTIONS, check_coverage, plan_check_fields, plan_check_table, prompt};
use serde_json::Value;

static N: AtomicUsize = AtomicUsize::new(0);

fn tmp() -> PathBuf {
    let p = std::env::temp_dir().join(format!("b45-{}-{}", std::process::id(), N.fetch_add(1, Ordering::SeqCst)));
    let _ = fs::remove_dir_all(&p);
    fs::create_dir_all(&p).unwrap();
    p
}

fn write(root: &Path, rel: &str, text: &str) {
    let p = root.join(rel);
    fs::create_dir_all(p.parent().unwrap()).unwrap();
    fs::write(p, text).unwrap();
}

const PLAN_CHECK: &str = "\n## Plan check\n\nRead `PLAN.md` first (`PLAN.md:1`).\n\n\
### Sections\n\n\
- `Approach`: followed (`PLAN.md:3`, `src/main.rs:1`)\n\
- `Input`: followed (`PLAN.md:5`, `src/main.rs:2`)\n\
- `Data structures`: departed, a Vec in place of the heap (`PLAN.md:7`, `src/main.rs:3`)\n\
- `Algorithm`: followed (`PLAN.md:9`, `src/main.rs:2`)\n\
- `Edge cases`: not done (`PLAN.md:11`)\n\n\
### Planned tests\n\n\
- `sums_the_example`: found, passed (`src/main.rs:3`)\n\
- `handles_empty`: found, failed (`src/main.rs:3`)\n\
- `rejects_negative`: not found\n\
- `ties_break_low`: not found\n\n\
### Added tests\n\n\
- `large_input_is_fast`: passed (`src/main.rs:3`)\n\n\
### Departures\n\n\
- Reported: the Vec in place of the heap (`T2`)\n\
- Unreported: sorts the input first (`src/main.rs:2`)\n\
- unreported: reads stdin whole (`src/main.rs:1`)\n\n\
### Gaps\n\n\
- the plan leaves the tie rule open\n\
- the plan leaves the input encoding open\n\
- the plan leaves the output format open\n";

fn decision(with_plan_check: bool) -> String {
    let mut s = String::from("---\nprinciple: \"selection\"\ncategory: sorting and selection\ncatalog_version: 1\n---\n\n# Decision record\n");
    if with_plan_check {
        s.push_str(PLAN_CHECK);
    }
    for h in ["Design problem", "Cues", "Design decisions", "Alternatives", "Departures", "Tests and self-test", "Limits"] {
        s.push_str(&format!("\n## {h}\n\nThe rig read the text (`T2`) and built it (`src/main.rs:2`).\n"));
    }
    s
}

fn repo(with_plan_check: bool) -> PathBuf {
    let root = tmp();
    for rig in ["alpha", "beta"] {
        let d = format!("2026/rigs/{rig}/day-03");
        write(&root, &format!("{d}/DECISION.md"), &decision(with_plan_check));
        write(&root, &format!("{d}/PLAN.md"), &"plan line\n".repeat(12));
        write(&root, &format!("{d}/TRANSCRIPT.md"), "# T\n\nT1 text\n\nT2 call\n");
        write(&root, &format!("{d}/src/main.rs"), "fn main() {\n    let x = 1;\n    let y = 2;\n}\n");
    }
    write(&root, "2026/book/README.md", "# Book\n");
    let m = "```mermaid\nflowchart TD\n  A --> B\n```\n\n";
    write(&root, "2026/book/day-03.md", &format!("# Day 3\n\n## Part 1\n\n### The design problem\n\nText.\n\n{m}{m}### How the rigs differ\n\nThey differ.\n"));
    root
}

// ---- the prompt ---------------------------------------------------------------------------

#[test]
fn the_prompt_asks_for_the_plan_check_section_by_section() {
    let p = prompt(3, 1, &["alpha", "beta"]);
    assert!(p.contains("Plan check"), "{p}");
    assert!(p.contains("section by section"), "{p}");
    for s in ["Approach", "Input", "Data structures", "Algorithm", "Edge cases"] {
        assert!(p.contains(s), "{s} missing from:\n{p}");
    }
    for m in ["followed", "departed", "not done"] {
        assert!(p.contains(m), "{m} missing");
    }
}

#[test]
fn the_prompt_asks_for_pointers_to_the_plan_and_the_code() {
    let p = prompt(3, 1, &["alpha"]);
    assert!(p.contains("PLAN.md:"), "a plan pointer such as PLAN.md:12 is not shown");
    assert!(p.contains("src/main.rs:"), "a code pointer is not shown");
}

#[test]
fn the_prompt_asks_for_tests_departures_and_gaps() {
    let p = prompt(3, 1, &["alpha"]).to_lowercase();
    assert!(p.contains("not found"), "planned tests found or not found");
    assert!(p.contains("unreported"), "unreported departures");
    assert!(p.contains("gap"), "gaps in the plan");
    assert!(p.contains("added"), "tests the build added beyond the plan");
}

#[test]
fn the_prompt_puts_the_plan_check_first_in_the_record() {
    let p = prompt(3, 1, &["alpha"]);
    let plan_check = p.find("Plan check").unwrap();
    let cues = p.find("`Cues`").expect("the record headings stay in the prompt");
    assert!(plan_check < cues, "the record opens with the plan check");
}

// ---- the coverage check -------------------------------------------------------------------

#[test]
fn plan_check_is_a_required_section() {
    assert!(REQUIRED_SECTIONS.contains(&"Plan check"));
}

#[test]
fn a_record_holding_the_plan_check_passes_coverage() {
    let root = repo(true);
    let problems = check_coverage(&root, 2026, 3, 1, &["alpha", "beta"]);
    assert!(problems.is_empty(), "{problems:?}");
}

#[test]
fn a_record_without_a_plan_check_fails_coverage() {
    let root = repo(false);
    let problems = check_coverage(&root, 2026, 3, 1, &["alpha", "beta"]);
    assert!(problems.iter().any(|p| p.contains("Plan check") && p.contains("alpha")), "{problems:?}");
    assert!(problems.iter().any(|p| p.contains("Plan check") && p.contains("beta")), "{problems:?}");
}

// ---- the counts ---------------------------------------------------------------------------

fn int(m: &serde_json::Map<String, Value>, k: &str) -> i64 {
    m.get(k).unwrap_or_else(|| panic!("{k} missing from {m:?}")).as_i64().unwrap_or_else(|| panic!("{k} not an integer"))
}

#[test]
fn the_counts_are_read_into_the_row() {
    let m = plan_check_fields(&decision(true));
    assert_eq!(int(&m, "plan_sections_followed"), 3);
    assert_eq!(int(&m, "plan_sections_departed"), 1);
    assert_eq!(int(&m, "plan_tests_found"), 2);
    assert_eq!(int(&m, "plan_tests_added"), 1);
    assert_eq!(int(&m, "plan_unreported_departures"), 2);
    assert_eq!(int(&m, "plan_gaps"), 3);
}

#[test]
fn an_unreported_departure_is_counted_and_a_reported_one_is_not() {
    let d = "## Plan check\n\n### Departures\n\n- Reported: swapped the heap for a Vec (`T2`)\n- Unreported: sorts first (`src/main.rs:2`)\n";
    assert_eq!(int(&plan_check_fields(d), "plan_unreported_departures"), 1);
    let d = "## Plan check\n\n### Departures\n\n- Reported: swapped the heap for a Vec (`T2`)\n";
    assert_eq!(int(&plan_check_fields(d), "plan_unreported_departures"), 0);
}

#[test]
fn a_planned_test_the_build_never_wrote_is_not_found() {
    let d = "## Plan check\n\n### Planned tests\n\n- `a`: found, passed\n- `b`: not found\n- `c`: not found\n";
    let m = plan_check_fields(d);
    assert_eq!(int(&m, "plan_tests_found"), 1);
    let d = "## Plan check\n\n### Planned tests\n\n- `b`: not found\n";
    assert_eq!(int(&plan_check_fields(d), "plan_tests_found"), 0);
}

#[test]
fn a_not_done_section_is_neither_followed_nor_departed() {
    let d = "## Plan check\n\n### Sections\n\n- `Approach`: not done\n- `Input`: not done\n";
    let m = plan_check_fields(d);
    assert_eq!(int(&m, "plan_sections_followed"), 0);
    assert_eq!(int(&m, "plan_sections_departed"), 0);
}

#[test]
fn bullets_outside_the_plan_check_are_not_counted() {
    let d = format!("{}\n## Limits\n\n- the plan leaves nothing open\n- followed\n", decision(true));
    let m = plan_check_fields(&d);
    assert_eq!(int(&m, "plan_gaps"), 3);
    assert_eq!(int(&m, "plan_sections_followed"), 3);
}

// ---- the chapter's table ------------------------------------------------------------------

fn cells(line: &str) -> Vec<String> {
    line.trim().trim_matches('|').split('|').map(|c| c.trim().to_string()).collect()
}

#[test]
fn the_plan_check_table_names_every_rig_with_its_counts() {
    let other = "## Plan check\n\n### Sections\n\n- `Approach`: followed\n\n### Gaps\n\n- one\n- two\n";
    let (a, g) = (decision(true), decision(false));
    let t = plan_check_table(&[("alpha", a.as_str()), ("beta", other), ("gamma", g.as_str())]);
    let rows: Vec<&str> = t.lines().filter(|l| l.trim_start().starts_with('|')).collect();
    assert!(rows.len() >= 5, "header, separator and three rigs:\n{t}");
    let row = |rig: &str| {
        let r = rows.iter().find(|l| cells(l).first().map(String::as_str) == Some(rig)).unwrap_or_else(|| panic!("{rig} row missing:\n{t}"));
        cells(r)
    };
    assert_eq!(row("alpha")[1..], ["3", "1", "2", "1", "2", "3"]);
    assert_eq!(row("beta")[1..], ["1", "0", "0", "0", "0", "2"]);
    assert_eq!(row("gamma").len(), 7, "a rig with no plan check still has a row");
}
