//! Acceptance tests for B-12: harden core types (docs/plan.md#core-types).
//! Standard library only.
//!
//! API fixed by these tests, on top of the one in `b01_core_types.rs`:
//!
//! * `factory_core::PuzzleIssue::parse(author: &str, body: &str) -> Result<_, E>`,
//!   expected author `hasami-scootersoft`, header `factory-puzzle v1`, fields
//!   `day`, `part`, `input`, `url`, all required. Pub fields `day: u8`,
//!   `part: u8`, `input: String`, `url: String`, `text: String` (everything after
//!   the field block and its blank line, never interpreted). `render(&self) -> String`;
//!   `Debug + PartialEq`. `E` implements `Debug`.
//! * `RunRecord::to_jsonl` writes only rows `from_jsonl` can read back. A record
//!   whose pub `answer: Option<String>` fails the answer pattern is written with
//!   `answer` absent and `verdict` set to `invalid-answer`, which `from_jsonl` accepts.
//! * The existing parsers apply the value patterns of the spec. Fixtures here use
//!   values that match them (rig `rig-a`, branch `solve/day-05-a`, and so on).

use factory_core::{BuildIssue, PuzzleIssue, ResultComment, RigConfig, RunRecord, Verdict};

const SCOTT: &str = "scottrfrancis";
const HASAMI: &str = "hasami-scootersoft";

fn h(c: char) -> String {
    c.to_string().repeat(40)
}

// ---------- fixtures ----------

const PUZZLE: &str = "factory-puzzle v1\nday: 5\npart: 1\ninput: 2026/day-05/input.txt\nurl: https://adventofcode.com/2026/day/5";

fn puzzle_body() -> String {
    format!("{PUZZLE}\n\n--- Day 5: Test ---\nSome text: with colons.\n")
}

const ISSUE: &str = "factory-build v1\nid: B-05\nspec: docs/plan.md#controller\ndepends-on: B-02, B-03";

fn puzzle_result() -> String {
    format!(
        "factory-result v1\nkind: puzzle\npart: 1\nrig: rig-a\nbranch: solve/day-05-a\nbase: {}\ncommit: {}\nanswer: 1234",
        h('a'),
        h('b')
    )
}

fn build_result() -> String {
    format!(
        "factory-result v1\nkind: build\nrig: rig-a\nbranch: build/b-05\nbase: {}\ncommit: {}\ntests: crates/controller/tests/b05_controller.rs",
        h('a'),
        h('b')
    )
}

fn verdict() -> String {
    format!("factory-verdict v1\ncommit: {}\nanswer: 99\nresult: too-high", h('c'))
}

fn rig_toml(name: &str) -> String {
    format!("[rigs.\"{name}\"]\nharness = \"pi\"\nmodel = \"m\"\nprovider = \"p\"\n")
}

// ---------- puzzle issue ----------

#[test]
fn puzzle_issue_parses_and_round_trips() {
    let i = PuzzleIssue::parse(HASAMI, &puzzle_body()).expect("valid puzzle issue");
    assert_eq!(i.day, 5);
    assert_eq!(i.part, 1);
    assert_eq!(i.input, "2026/day-05/input.txt");
    assert_eq!(i.url, "https://adventofcode.com/2026/day/5");
    assert!(i.text.starts_with("--- Day 5: Test ---\nSome text: with colons."), "{:?}", i.text);
    let out = i.render();
    assert_eq!(out.lines().next(), Some("factory-puzzle v1"));
    assert_eq!(PuzzleIssue::parse(HASAMI, &out).unwrap(), i);
}

#[test]
fn puzzle_issue_text_is_never_interpreted() {
    let text = "day: 9\nfactory-result v1\nkind: build\n\nid: B-99\nno colon here\n-rf";
    let i = PuzzleIssue::parse(HASAMI, &format!("{PUZZLE}\n\n{text}")).expect("text is opaque");
    assert_eq!(i.day, 5);
    assert!(i.text.starts_with(text), "{:?}", i.text);
}

#[test]
fn puzzle_issue_only_from_hasami() {
    assert!(PuzzleIssue::parse(SCOTT, &puzzle_body()).is_err());
    assert!(PuzzleIssue::parse("hasami-scootersoft2", &puzzle_body()).is_err());
    assert!(PuzzleIssue::parse("hasami-scootersof", &puzzle_body()).is_err());
    assert!(PuzzleIssue::parse("", &puzzle_body()).is_err());
}

#[test]
fn puzzle_issue_header_and_structure() {
    let ok = |b: &str| PuzzleIssue::parse(HASAMI, b).is_ok();
    assert!(!ok(&puzzle_body().replace("factory-puzzle v1", "factory-puzzle v10")));
    assert!(!ok(&puzzle_body().replace("factory-puzzle v1", "factory-puzzle v2")));
    assert!(!ok(&puzzle_body().replace("factory-puzzle v1", "factory-build v1")));
    assert!(!ok(&format!("Intro\n{}", puzzle_body())));
    assert!(!ok(&format!("\n{}", puzzle_body())));
    for key in ["day", "part", "input", "url"] {
        let without: Vec<&str> = puzzle_body().leak().lines().filter(|l| !l.starts_with(&format!("{key}:"))).collect();
        assert!(!ok(&without.join("\n")), "missing {key} accepted");
    }
    assert!(!ok(&puzzle_body().replace("part: 1\n", "part: 1\npart: 2\n")), "duplicate");
    assert!(!ok(&puzzle_body().replace("part: 1\n", "part: 1\nextra: 1\n")), "unknown field");
    assert!(!ok(&puzzle_body().replace("part: 1\n", "part: 1\nprose\n")), "prose between fields");
    assert!(!ok(&format!("{PUZZLE}\ntext straight after the block")), "no blank line");
}

#[test]
fn puzzle_issue_day_and_part_ranges() {
    let with = |k: &str, v: &str| {
        let old = if k == "day" { "day: 5" } else { "part: 1" };
        PuzzleIssue::parse(HASAMI, &puzzle_body().replace(old, &format!("{k}: {v}"))).is_ok()
    };
    assert!(with("day", "1"));
    assert!(with("day", "25"));
    for bad in ["0", "26", "100", "-1", "5.0", "five", "+5", "5 6", "255", "256", "99999999999"] {
        assert!(!with("day", bad), "day {bad:?} accepted");
    }
    assert!(with("part", "2"));
    for bad in ["0", "3", "-1", "11", "one", "1,2", "01"] {
        assert!(!with("part", bad), "part {bad:?} accepted");
    }
}

#[test]
fn puzzle_issue_input_path_pattern() {
    let with = |v: &str| PuzzleIssue::parse(HASAMI, &puzzle_body().replace("2026/day-05/input.txt", v)).is_ok();
    assert!(with("2026/day-25/input.txt"));
    for bad in [
        "2025/day-05/input.txt",
        "2026/day-5/input.txt",
        "2026/day-005/input.txt",
        "2026/day-05/input.txt2",
        "2026/day-05/input.txt/x",
        "2026/day-05/../input.txt",
        "2026/day-05/../../etc/passwd",
        "/2026/day-05/input.txt",
        "-2026/day-05/input.txt",
        "2026/day-05/puzzle.md",
        "2026/day-aa/input.txt",
        "2026/day-05/input txt",
        "2026/day-05/input.txt$x",
    ] {
        assert!(!with(bad), "input {bad:?} accepted");
    }
}

#[test]
fn puzzle_issue_empty_and_unspaced_values() {
    let ok = |b: &str| PuzzleIssue::parse(HASAMI, b).is_ok();
    assert!(!ok(&puzzle_body().replace("url: https://adventofcode.com/2026/day/5", "url: ")));
    assert!(!ok(&puzzle_body().replace("url: https://adventofcode.com/2026/day/5", "url:")));
    assert!(!ok(&puzzle_body().replace("day: 5", "day:5")));
}

// ---------- near misses, every format ----------

#[test]
fn near_miss_accounts() {
    for a in ["scottrfrancis2", "scottrfrancis-bot", "scottrfranci", "Scottrfrancis", " scottrfrancis", "scottrfrancis "] {
        assert!(BuildIssue::parse(a, ISSUE).is_err(), "issue from {a:?}");
        assert!(ResultComment::parse(a, &puzzle_result()).is_err(), "result from {a:?}");
        assert!(ResultComment::parse(a, &build_result()).is_err(), "result from {a:?}");
    }
    for a in ["hasami-scootersoft2", "hasami-scootersoft-bot", "hasami", "Hasami-scootersoft", "hasami-scootersoft "] {
        assert!(Verdict::parse(a, &verdict()).is_err(), "verdict from {a:?}");
    }
    // The baseline values do parse, so the rejections above are about the account.
    assert!(BuildIssue::parse(SCOTT, ISSUE).is_ok());
    assert!(ResultComment::parse(SCOTT, &puzzle_result()).is_ok());
    assert!(ResultComment::parse(SCOTT, &build_result()).is_ok());
    assert!(Verdict::parse(HASAMI, &verdict()).is_ok());
}

#[test]
fn near_miss_longer_version_in_every_header() {
    assert!(BuildIssue::parse(SCOTT, &ISSUE.replace("factory-build v1", "factory-build v10")).is_err());
    assert!(BuildIssue::parse(SCOTT, &ISSUE.replace("factory-build v1", "factory-build v1.0")).is_err());
    for r in [puzzle_result(), build_result()] {
        assert!(ResultComment::parse(SCOTT, &r.replace("factory-result v1", "factory-result v10")).is_err());
        assert!(ResultComment::parse(SCOTT, &r.replace("factory-result v1", "factory-result v1.0")).is_err());
    }
    assert!(Verdict::parse(HASAMI, &verdict().replace("factory-verdict v1", "factory-verdict v10")).is_err());
    assert!(Verdict::parse(HASAMI, &verdict().replace("factory-verdict v1", "factory-verdict v1.0")).is_err());
}

#[test]
fn near_miss_prose_before_the_header() {
    let pre = |s: &str| format!("Here you go:\n{s}");
    assert!(BuildIssue::parse(SCOTT, &pre(ISSUE)).is_err());
    assert!(ResultComment::parse(SCOTT, &pre(&puzzle_result())).is_err());
    assert!(ResultComment::parse(SCOTT, &pre(&build_result())).is_err());
    assert!(Verdict::parse(HASAMI, &pre(&verdict())).is_err());
    assert!(Verdict::parse(HASAMI, &format!("\n{}", verdict())).is_err());
    assert!(Verdict::parse(HASAMI, &format!("\n\n{}", verdict())).is_err());
}

#[test]
fn near_miss_prose_between_fields() {
    let mid = |s: &str, after: &str| s.replacen(after, &format!("{after}\nsome prose"), 1);
    assert!(BuildIssue::parse(SCOTT, &mid(ISSUE, "id: B-05")).is_err());
    assert!(ResultComment::parse(SCOTT, &mid(&puzzle_result(), "part: 1")).is_err());
    assert!(ResultComment::parse(SCOTT, &mid(&build_result(), "kind: build")).is_err());
    assert!(Verdict::parse(HASAMI, &mid(&verdict(), "answer: 99")).is_err());
    // A prose line that itself contains a colon but not ": " is no field either.
    assert!(Verdict::parse(HASAMI, &mid(&verdict(), "answer: 99").replace("some prose", "note:x")).is_err());
}

#[test]
fn near_miss_blank_line_between_fields() {
    let v = verdict().replacen("\nanswer", "\n\nanswer", 1);
    assert!(Verdict::parse(HASAMI, &v).is_err());
    let r = puzzle_result().replacen("\nrig:", "\n\nrig:", 1);
    assert!(ResultComment::parse(SCOTT, &r).is_err());
}

#[test]
fn near_miss_line_without_colon_space() {
    assert!(BuildIssue::parse(SCOTT, &ISSUE.replace("id: B-05", "id:B-05")).is_err());
    assert!(BuildIssue::parse(SCOTT, &ISSUE.replace("id: B-05", "id B-05")).is_err());
    assert!(ResultComment::parse(SCOTT, &puzzle_result().replace("part: 1", "part:1")).is_err());
    assert!(ResultComment::parse(SCOTT, &build_result().replace("rig: rig-a", "rig:rig-a")).is_err());
    assert!(Verdict::parse(HASAMI, &verdict().replace("result: too-high", "result:too-high")).is_err());
    assert!(Verdict::parse(HASAMI, &verdict().replace("answer: 99", "answer 99")).is_err());
}

#[test]
fn near_miss_empty_values() {
    assert!(BuildIssue::parse(SCOTT, &ISSUE.replace("spec: docs/plan.md#controller", "spec: ")).is_err());
    assert!(BuildIssue::parse(SCOTT, &ISSUE.replace("spec: docs/plan.md#controller", "spec:")).is_err());
    assert!(BuildIssue::parse(SCOTT, &ISSUE.replace("depends-on: B-02, B-03", "depends-on: ")).is_err());
    assert!(ResultComment::parse(SCOTT, &puzzle_result().replace("answer: 1234", "answer: ")).is_err());
    assert!(ResultComment::parse(SCOTT, &puzzle_result().replace("rig: rig-a", "rig: ")).is_err());
    assert!(ResultComment::parse(SCOTT, &build_result().replace("tests: crates/controller/tests/b05_controller.rs", "tests: ")).is_err());
    assert!(Verdict::parse(HASAMI, &verdict().replace("answer: 99", "answer: ")).is_err());
    assert!(Verdict::parse(HASAMI, &verdict().replace("result: too-high", "result: ")).is_err());
}

#[test]
fn near_miss_hashes() {
    for field in ['a', 'b'] {
        for bad in [
            "a".repeat(39),
            "a".repeat(41),
            format!("{}A", "a".repeat(39)),
            format!("{}g", "a".repeat(39)),
            format!("-{}", "a".repeat(39)),
            format!(" {}", "a".repeat(39)),
        ] {
            let r = puzzle_result().replace(&h(field), &bad);
            assert!(ResultComment::parse(SCOTT, &r).is_err(), "result hash {bad:?}");
            let r = build_result().replace(&h(field), &bad);
            assert!(ResultComment::parse(SCOTT, &r).is_err(), "result hash {bad:?}");
        }
    }
    for bad in ["c".repeat(39), "c".repeat(41), "C".repeat(40), format!("{}C", "c".repeat(39))] {
        assert!(Verdict::parse(HASAMI, &verdict().replace(&h('c'), &bad)).is_err(), "verdict hash {bad:?}");
    }
}

// ---------- rig names ----------

#[test]
fn rig_name_pattern_in_the_result_comment() {
    let ok = |rig: &str| ResultComment::parse(SCOTT, &puzzle_result().replace("rig: rig-a", &format!("rig: {rig}"))).is_ok();
    assert!(ok("a"));
    assert!(ok("rig-a"));
    assert!(ok("a0-9"));
    assert!(ok(&format!("a{}", "b".repeat(31))), "32 characters is the limit");
    for bad in [
        "A", "Rig", "1rig", "-rig", "--option", "rig a", "rig..a", "..", "ri$g", "$HOME", "rig_a", "rig.a",
        "rig/a", "rig;ls", "rig`x`", "rïg",
    ] {
        assert!(!ok(bad), "rig {bad:?} accepted");
    }
    assert!(!ok(&format!("a{}", "b".repeat(32))), "33 characters");
}

#[test]
fn rig_name_pattern_in_the_rig_config() {
    assert!(RigConfig::parse(&rig_toml("rig-a")).is_ok());
    assert!(RigConfig::parse(&rig_toml("a")).is_ok());
    assert!(RigConfig::parse(&rig_toml(&format!("a{}", "b".repeat(31)))).is_ok());
    for bad in ["A", "1rig", "-rig", "rig a", "rig..a", "ri$g", "rig_a", "", &format!("a{}", "b".repeat(32))] {
        assert!(RigConfig::parse(&rig_toml(bad)).is_err(), "rig {bad:?} accepted");
    }
}

// ---------- branches ----------

#[test]
fn branch_pattern() {
    let ok = |b: &str| ResultComment::parse(SCOTT, &puzzle_result().replace("branch: solve/day-05-a", &format!("branch: {b}"))).is_ok();
    assert!(ok("solve/day-05-a"));
    assert!(ok("build/b-12"));
    assert!(ok("build/A"));
    assert!(ok(&format!("solve/a{}", "b".repeat(62))), "63 characters after the slash is the limit");
    for bad in [
        "main",
        "feature/x",
        "solve",
        "solve/",
        "build/-x",
        "-build/x",
        "--upload-pack=x",
        "build/a b",
        "build/a..b",
        "build/..",
        "build/$x",
        "build/a$",
        "build/a_b",
        "build/a.b",
        "build/a/b",
        "build//x",
        "build/x;ls",
        "Build/x",
        "solve /x",
        "build/é",
    ] {
        assert!(!ok(bad), "branch {bad:?} accepted");
    }
    assert!(!ok(&format!("solve/a{}", "b".repeat(63))), "64 characters after the slash");
    let b = build_result().replace("branch: build/b-05", "branch: day-01-a");
    assert!(ResultComment::parse(SCOTT, &b).is_err(), "build results use the same pattern");
}

// ---------- acceptance test paths ----------

#[test]
fn test_path_pattern() {
    let base = "crates/controller/tests/b05_controller.rs";
    let ok = |p: &str| ResultComment::parse(SCOTT, &build_result().replace(base, p)).is_ok();
    assert!(ok(base));
    assert!(ok("crates/factory-core/tests/b12_Hardening-2.rs"));
    assert!(ok("crates/a0/tests/x.rs"));
    for bad in [
        "crates/Controller/tests/x.rs",
        "crates/controller/src/x.rs",
        "crates/controller/tests/x.txt",
        "crates/controller/tests/x.rs.sh",
        "crates/controller/tests/sub/x.rs",
        "crates/controller/tests/../x.rs",
        "crates/../tests/x.rs",
        "crates//tests/x.rs",
        "crates/controller/tests/.rs",
        "crates/controller/tests/a.b.rs",
        "crates/controller/tests/a b.rs",
        "crates/controller/tests/$x.rs",
        "crates/controller/tests/x.rs;ls",
        "/crates/controller/tests/x.rs",
        "-crates/controller/tests/x.rs",
        "--exec=x",
        "tests/x.rs",
        "x.rs",
    ] {
        assert!(!ok(bad), "tests path {bad:?} accepted");
    }
}

// ---------- build ids ----------

#[test]
fn build_id_pattern() {
    let ok = |id: &str| BuildIssue::parse(SCOTT, &ISSUE.replace("id: B-05", &format!("id: {id}"))).is_ok();
    assert!(ok("B-00"));
    assert!(ok("B-99"));
    for bad in ["B-5", "B-123", "b-05", "B05", "B-0x", "B--5", "-B-05", "B-05 B-06", "B-05;x", "B-", "A-05", "B-+5"] {
        assert!(!ok(bad), "id {bad:?} accepted");
    }
}

#[test]
fn depends_on_lists_build_ids_or_none() {
    let with = |d: &str| BuildIssue::parse(SCOTT, &ISSUE.replace("depends-on: B-02, B-03", &format!("depends-on: {d}")));
    assert!(with("none").expect("none is valid").depends_on.is_empty());
    assert_eq!(with("B-02").unwrap().depends_on, vec!["B-02".to_string()]);
    assert_eq!(with("B-02, B-03").unwrap().depends_on.len(), 2);
    for bad in ["B-2", "B-02, B-3", "B-02,, B-03", "-B-02", "B-02 B-03", "None", "B-02, none", "B-123"] {
        assert!(with(bad).is_err(), "depends-on {bad:?} accepted");
    }
}

#[test]
fn no_value_starts_with_a_dash() {
    assert!(BuildIssue::parse(SCOTT, &ISSUE.replace("spec: docs/plan.md#controller", "spec: -docs/plan.md#controller")).is_err());
    assert!(BuildIssue::parse(SCOTT, &ISSUE.replace("spec: docs/plan.md#controller", "spec: --help")).is_err());
    assert!(ResultComment::parse(SCOTT, &puzzle_result().replace("rig: rig-a", "rig: -rig-a")).is_err());
    assert!(ResultComment::parse(SCOTT, &puzzle_result().replace("solve/day-05-a", "-solve/day-05-a")).is_err());
    assert!(ResultComment::parse(SCOTT, &puzzle_result().replace("solve/day-05-a", "--force")).is_err());
}

// ---------- the run record writes only what it can read back ----------

fn record_line() -> String {
    let s = |v: &str| format!("\"{v}\"");
    let f: Vec<(&str, String)> = vec![
        ("rig", s("rig-a")),
        ("harness", s("claude-code")),
        ("harness_version", s("2.1.0")),
        ("model", s("opus-5.5")),
        ("provider", s("anthropic")),
        ("effort", s("high")),
        ("controller", s("factory-controller")),
        ("controller_version", s("0.1.0")),
        ("language", s("rust")),
        ("issue_kind", s("puzzle")),
        ("issue_id", s("day-05")),
        ("role", s("solver")),
        ("started_at", s("2026-12-05T21:00:00Z")),
        ("ended_at", s("2026-12-05T21:10:00Z")),
        ("wall_seconds", "600.0".into()),
        ("model_seconds", "420.5".into()),
        ("tokens_input", "1".into()),
        ("tokens_cached", "2".into()),
        ("tokens_output", "3".into()),
        ("tokens_reasoning", "4".into()),
        ("cost_usd", "0.42".into()),
        ("tool_calls", "17".into()),
        ("test_runs", "4".into()),
        ("failed_builds", "1".into()),
        ("failed_attempts", "0".into()),
        ("answer", s("1234")),
        ("verdict", s("accepted")),
        ("build_seconds", "21.5".into()),
        ("run_seconds", "0.3".into()),
        ("lines_of_code", "88".into()),
        ("mode", s("live")),
    ];
    let body: Vec<String> = f.iter().map(|(k, v)| format!("\"{k}\":{v}")).collect();
    format!("{{{}}}", body.join(","))
}

#[test]
fn a_valid_answer_is_recorded_unchanged() {
    let r = RunRecord::from_jsonl(&record_line()).unwrap();
    assert_eq!(r.answer.as_deref(), Some("1234"));
    let back = RunRecord::from_jsonl(&r.to_jsonl()).unwrap();
    assert_eq!(back.answer.as_deref(), Some("1234"));
    assert_eq!(back.verdict.as_deref(), Some("accepted"));
    assert_eq!(back, r);
}

#[test]
fn an_invalid_answer_is_recorded_as_absent_with_verdict_invalid_answer() {
    let long = "9".repeat(65);
    for bad in ["12 34", "12.5", "x;y", "a_b", "é", "", long.as_str(), "1\n2", "\"quoted\""] {
        let mut r = RunRecord::from_jsonl(&record_line()).unwrap();
        r.answer = Some(bad.to_string());
        let line = r.to_jsonl();
        assert!(!line.contains('\n'), "one line for {bad:?}");
        let back = RunRecord::from_jsonl(&line).unwrap_or_else(|e| panic!("row for {bad:?} unreadable: {e:?}"));
        assert_eq!(back.answer, None, "answer {bad:?} kept");
        assert_eq!(back.verdict.as_deref(), Some("invalid-answer"), "verdict for {bad:?}");
        if bad.len() > 3 {
            assert!(!line.contains(bad), "the bad answer {bad:?} leaked into the row");
        }
        assert_eq!(RunRecord::from_jsonl(&back.to_jsonl()).unwrap(), back, "stable once written");
    }
}

#[test]
fn an_invalid_answer_replaces_any_other_verdict_but_keeps_the_rest() {
    let mut r = RunRecord::from_jsonl(&record_line()).unwrap();
    r.answer = Some("1 2".into());
    r.verdict = Some("wrong".into());
    let back = RunRecord::from_jsonl(&r.to_jsonl()).unwrap();
    assert_eq!(back.verdict.as_deref(), Some("invalid-answer"));
    assert_eq!(back.rig, "rig-a");
    assert_eq!(back.tokens_input, 1);
    assert_eq!(back.tokens_reasoning, 4);
}

#[test]
fn the_invalid_answer_verdict_reads_back() {
    let line = record_line().replace("\"answer\":\"1234\"", "\"answer\":null").replace("\"accepted\"", "\"invalid-answer\"");
    let r = RunRecord::from_jsonl(&line).expect("invalid-answer is a verdict word in a record");
    assert_eq!(r.answer, None);
    assert_eq!(r.verdict.as_deref(), Some("invalid-answer"));
    let bad = record_line().replace("\"accepted\"", "\"maybe\"");
    assert!(RunRecord::from_jsonl(&bad).is_err(), "other unknown words stay rejected");
}
