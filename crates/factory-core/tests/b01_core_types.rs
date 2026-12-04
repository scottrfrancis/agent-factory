//! Acceptance tests for B-01: core types (docs/plan.md#core-types).
//! Standard library only.
//!
//! The spec names no Rust items, so these tests fix the public API:
//!
//! * `factory_core::BuildIssue::parse(author: &str, body: &str) -> Result<_, E>`
//!   with pub fields `id: String`, `spec: String`, `depends_on: Vec<String>`;
//!   expected author `scottrfrancis`.
//! * `factory_core::ResultComment::parse(author, body)`, expected author
//!   `scottrfrancis`; pub fields `kind: String` ("puzzle"|"build"),
//!   `part: Option<u8>`, `rig`, `branch`, `base`, `commit`: `String`,
//!   `answer: Option<String>`, `tests: Option<String>`.
//! * `factory_core::Verdict::parse(author, body)`, expected author
//!   `hasami-scootersoft`; pub fields `commit: String`,
//!   `answer: Option<String>`, `result: String`, `wait_seconds: Option<u64>`.
//! * Each of those three has `render(&self) -> String`, and derives
//!   `Debug` and `PartialEq`. `E` implements `Debug`.
//! * `factory_core::RigConfig::parse(toml: &str) -> Result<_, E>` and
//!   `render(&self) -> String`; TOML is one `[rigs.<name>]` table per rig with
//!   required string keys `harness`, `model`, `provider` and optional `effort`;
//!   unknown keys are rejected. Pub field `rigs: Vec<Rig>`, where `Rig` has pub
//!   `name`, `harness`, `model`, `provider`: `String` and `effort: Option<String>`.
//! * `factory_core::RunRecord::from_jsonl(line: &str) -> Result<_, E>` and
//!   `to_jsonl(&self) -> String` (one line, no newline); `Debug + PartialEq`.
//!   JSON keys are listed in `record_json`. Optional keys (absent or null):
//!   `queue_wait_seconds`, `answer`, `verdict`. Pub fields `rig`, `role`,
//!   `mode`: `String`, and integer `tokens_input`, `tokens_cached`,
//!   `tokens_output`, `tokens_reasoning`.

use factory_core::{BuildIssue, ResultComment, RigConfig, RunRecord, Verdict};

const SCOTT: &str = "scottrfrancis";
const HASAMI: &str = "hasami-scootersoft";

fn h(c: char) -> String {
    c.to_string().repeat(40)
}

// ---------- build issue ----------

const ISSUE: &str = "factory-build v1\nid: B-05\nspec: docs/plan.md#controller\ndepends-on: B-02, B-03";

#[test]
fn build_issue_parses_and_round_trips() {
    let i = BuildIssue::parse(SCOTT, ISSUE).expect("valid issue");
    assert_eq!(i.id, "B-05");
    assert_eq!(i.spec, "docs/plan.md#controller");
    assert_eq!(i.depends_on, vec!["B-02".to_string(), "B-03".to_string()]);
    let out = i.render();
    assert_eq!(out.lines().next(), Some("factory-build v1"));
    assert_eq!(BuildIssue::parse(SCOTT, &out).unwrap(), i);
}

#[test]
fn build_issue_allows_prose_after_the_block() {
    let body = format!("{ISSUE}\n\nBuild the controller.\n");
    assert_eq!(BuildIssue::parse(SCOTT, &body).unwrap().id, "B-05");
}

#[test]
fn build_issue_rejects_wrong_account() {
    assert!(BuildIssue::parse(HASAMI, ISSUE).is_err());
    assert!(BuildIssue::parse("someone-else", ISSUE).is_err());
}

#[test]
fn build_issue_rejects_wrong_header_or_version() {
    assert!(BuildIssue::parse(SCOTT, &ISSUE.replace("factory-build v1", "factory-build v2")).is_err());
    assert!(BuildIssue::parse(SCOTT, &ISSUE.replace("factory-build v1", "factory-built v1")).is_err());
    assert!(BuildIssue::parse(SCOTT, &format!("hello\n{ISSUE}")).is_err());
}

#[test]
fn build_issue_rejects_missing_duplicate_and_unknown_fields() {
    assert!(BuildIssue::parse(SCOTT, &ISSUE.replace("id: B-05\n", "")).is_err());
    assert!(BuildIssue::parse(SCOTT, &ISSUE.replace("spec: docs/plan.md#controller\n", "")).is_err());
    assert!(BuildIssue::parse(SCOTT, &format!("{ISSUE}\nid: B-06")).is_err());
    assert!(BuildIssue::parse(SCOTT, &format!("{ISSUE}\nextra: 1")).is_err());
}

// ---------- result comment ----------

fn puzzle_result() -> String {
    format!(
        "factory-result v1\nkind: puzzle\npart: 1\nrig: rig-a\nbranch: solve/day-01-a\nbase: {}\ncommit: {}\nanswer: 1234",
        h('a'),
        h('b')
    )
}

fn build_result() -> String {
    format!(
        "factory-result v1\nkind: build\nrig: rig-a\nbranch: build/b-05\nbase: {}\ncommit: {}\ntests: crates/controller/tests/b05.rs",
        h('a'),
        h('b')
    )
}

#[test]
fn result_puzzle_round_trips() {
    let r = ResultComment::parse(SCOTT, &puzzle_result()).expect("valid");
    assert_eq!(r.kind, "puzzle");
    assert_eq!(r.part, Some(1));
    assert_eq!(r.rig, "rig-a");
    assert_eq!(r.branch, "solve/day-01-a");
    assert_eq!(r.base, h('a'));
    assert_eq!(r.commit, h('b'));
    assert_eq!(r.answer.as_deref(), Some("1234"));
    let out = r.render();
    assert_eq!(out.lines().next(), Some("factory-result v1"));
    assert_eq!(ResultComment::parse(SCOTT, &out).unwrap(), r);
}

#[test]
fn result_build_round_trips() {
    let r = ResultComment::parse(SCOTT, &build_result()).expect("valid");
    assert_eq!(r.kind, "build");
    assert_eq!(r.part, None);
    assert_eq!(r.answer, None);
    assert_eq!(r.tests.as_deref(), Some("crates/controller/tests/b05.rs"));
    assert_eq!(ResultComment::parse(SCOTT, &r.render()).unwrap(), r);
}

#[test]
fn result_rejects_wrong_account() {
    assert!(ResultComment::parse(HASAMI, &puzzle_result()).is_err());
    assert!(ResultComment::parse("someone-else", &build_result()).is_err());
}

#[test]
fn result_rejects_wrong_header_or_version() {
    let p = puzzle_result();
    assert!(ResultComment::parse(SCOTT, &p.replace("factory-result v1", "factory-result v2")).is_err());
    assert!(ResultComment::parse(SCOTT, &p.replace("factory-result v1", "factory-verdict v1")).is_err());
    assert!(ResultComment::parse(SCOTT, &format!("note\n{p}")).is_err());
}

#[test]
fn result_rejects_missing_required_fields() {
    let p = puzzle_result();
    for key in ["part", "rig", "branch", "base", "commit", "answer"] {
        let cut: String = p
            .lines()
            .filter(|l| !l.starts_with(&format!("{key}:")))
            .collect::<Vec<_>>()
            .join("\n");
        assert!(ResultComment::parse(SCOTT, &cut).is_err(), "missing {key} accepted");
    }
    let b = build_result();
    let cut: String = b.lines().filter(|l| !l.starts_with("tests:")).collect::<Vec<_>>().join("\n");
    assert!(ResultComment::parse(SCOTT, &cut).is_err(), "build without tests accepted");
}

#[test]
fn result_rejects_duplicate_and_unknown_fields() {
    assert!(ResultComment::parse(SCOTT, &format!("{}\nrig: B", puzzle_result())).is_err());
    assert!(ResultComment::parse(SCOTT, &format!("{}\nextra: x", puzzle_result())).is_err());
}

#[test]
fn result_rejects_bad_hashes() {
    let p = puzzle_result();
    assert!(ResultComment::parse(SCOTT, &p.replace(&h('b'), &"b".repeat(39))).is_err());
    assert!(ResultComment::parse(SCOTT, &p.replace(&h('b'), &"b".repeat(41))).is_err());
    assert!(ResultComment::parse(SCOTT, &p.replace(&h('b'), &"B".repeat(40))).is_err());
    assert!(ResultComment::parse(SCOTT, &p.replace(&h('b'), &"g".repeat(40))).is_err());
    assert!(ResultComment::parse(SCOTT, &p.replace(&h('a'), &"A".repeat(40))).is_err());
}

#[test]
fn result_answer_charset_and_length() {
    let p = puzzle_result();
    let with = |a: &str| p.replace("answer: 1234", &format!("answer: {a}"));
    assert!(ResultComment::parse(SCOTT, &with(&"x".repeat(64))).is_ok());
    assert!(ResultComment::parse(SCOTT, &with("ab-12,Cd")).is_ok());
    assert!(ResultComment::parse(SCOTT, &with(&"x".repeat(65))).is_err());
    for bad in ["12 34", "12.5", "a_b", "x;y", "é"] {
        assert!(ResultComment::parse(SCOTT, &with(bad)).is_err(), "{bad:?} accepted");
    }
}

// ---------- verdict ----------

fn verdict_text(result: &str) -> String {
    format!("factory-verdict v1\ncommit: {}\nanswer: 99\nresult: {result}", h('c'))
}

#[test]
fn verdict_round_trips_every_result_word() {
    for w in [
        "accepted", "too-high", "too-low", "wrong", "mismatch", "build-failed", "tests-failed",
        "not-red", "out-of-scope",
    ] {
        let v = Verdict::parse(HASAMI, &verdict_text(w)).unwrap_or_else(|e| panic!("{w}: {e:?}"));
        assert_eq!(v.result, w);
        assert_eq!(v.commit, h('c'));
        assert_eq!(v.answer.as_deref(), Some("99"));
        assert_eq!(v.wait_seconds, None);
        assert_eq!(Verdict::parse(HASAMI, &v.render()).unwrap(), v);
    }
}

#[test]
fn verdict_wait_carries_seconds() {
    let t = format!("{}\nwait-seconds: 120", verdict_text("wait"));
    let v = Verdict::parse(HASAMI, &t).unwrap();
    assert_eq!(v.wait_seconds, Some(120));
    assert_eq!(Verdict::parse(HASAMI, &v.render()).unwrap(), v);
    // required with wait, forbidden otherwise
    assert!(Verdict::parse(HASAMI, &verdict_text("wait")).is_err());
    assert!(Verdict::parse(HASAMI, &format!("{}\nwait-seconds: 5", verdict_text("wrong"))).is_err());
}

#[test]
fn verdict_without_answer_is_a_build_verdict() {
    let t = format!("factory-verdict v1\ncommit: {}\nresult: accepted", h('c'));
    let v = Verdict::parse(HASAMI, &t).unwrap();
    assert_eq!(v.answer, None);
    assert_eq!(Verdict::parse(HASAMI, &v.render()).unwrap(), v);
}

#[test]
fn verdict_rejects_wrong_account() {
    assert!(Verdict::parse(SCOTT, &verdict_text("accepted")).is_err());
    assert!(Verdict::parse("someone-else", &verdict_text("accepted")).is_err());
}

#[test]
fn verdict_rejects_wrong_header_or_version() {
    let t = verdict_text("accepted");
    assert!(Verdict::parse(HASAMI, &t.replace("verdict v1", "verdict v2")).is_err());
    assert!(Verdict::parse(HASAMI, &t.replace("factory-verdict", "factory-result")).is_err());
}

#[test]
fn verdict_rejects_missing_duplicate_unknown_fields_and_result_word() {
    let t = verdict_text("accepted");
    assert!(Verdict::parse(HASAMI, &t.replace("result: accepted", "")).is_err());
    assert!(Verdict::parse(HASAMI, &t.replace(&format!("commit: {}\n", h('c')), "")).is_err());
    assert!(Verdict::parse(HASAMI, &format!("{t}\nresult: wrong")).is_err());
    assert!(Verdict::parse(HASAMI, &format!("{t}\nextra: 1")).is_err());
    assert!(Verdict::parse(HASAMI, &verdict_text("maybe")).is_err());
}

#[test]
fn verdict_rejects_bad_hash_and_answer() {
    let t = verdict_text("accepted");
    assert!(Verdict::parse(HASAMI, &t.replace(&h('c'), &"c".repeat(39))).is_err());
    assert!(Verdict::parse(HASAMI, &t.replace(&h('c'), &"C".repeat(40))).is_err());
    assert!(Verdict::parse(HASAMI, &t.replace("answer: 99", &format!("answer: {}", "9".repeat(65)))).is_err());
    assert!(Verdict::parse(HASAMI, &t.replace("answer: 99", "answer: 9 9")).is_err());
}

// ---------- rig config ----------

const RIGS: &str = r#"
[rigs.a]
harness = "claude-code"
model = "opus-5.5"
provider = "anthropic"
effort = "high"

[rigs.c]
harness = "pi"
model = "coder"
provider = "omlx"
"#;

#[test]
fn rig_config_parses_and_round_trips() {
    let c = RigConfig::parse(RIGS).expect("valid");
    assert_eq!(c.rigs.len(), 2);
    let a = c.rigs.iter().find(|r| r.name == "a").expect("rig A");
    assert_eq!(a.harness, "claude-code");
    assert_eq!(a.model, "opus-5.5");
    assert_eq!(a.provider, "anthropic");
    assert_eq!(a.effort.as_deref(), Some("high"));
    let cc = c.rigs.iter().find(|r| r.name == "c").expect("rig C");
    assert_eq!(cc.effort, None);
    assert_eq!(RigConfig::parse(&c.render()).unwrap(), c);
}

#[test]
fn rig_config_rejects_bad_input() {
    assert!(RigConfig::parse("[rigs.A\nharness =").is_err(), "malformed toml");
    let no_model = "[rigs.A]\nharness = \"pi\"\nprovider = \"omlx\"\n";
    assert!(RigConfig::parse(no_model).is_err(), "missing model");
    let unknown = "[rigs.A]\nharness = \"pi\"\nmodel = \"m\"\nprovider = \"p\"\nbogus = 1\n";
    assert!(RigConfig::parse(unknown).is_err(), "unknown key");
    let wrong_type = "[rigs.A]\nharness = 3\nmodel = \"m\"\nprovider = \"p\"\n";
    assert!(RigConfig::parse(wrong_type).is_err(), "wrong type");
}

// ---------- run record ----------

const REQUIRED: &[&str] = &[
    "rig", "harness", "harness_version", "model", "provider", "effort", "controller",
    "controller_version", "language", "issue_kind", "issue_id", "role", "started_at", "ended_at",
    "wall_seconds", "model_seconds", "tokens_input", "tokens_cached", "tokens_output",
    "tokens_reasoning", "cost_usd", "tool_calls", "test_runs", "failed_builds", "failed_attempts",
    "build_seconds", "run_seconds", "lines_of_code", "mode",
];

fn fields() -> Vec<(&'static str, String)> {
    let s = |v: &str| format!("\"{v}\"");
    vec![
        ("rig", s("A")),
        ("harness", s("claude-code")),
        ("harness_version", s("2.1.0")),
        ("model", s("opus-5.5")),
        ("provider", s("anthropic")),
        ("effort", s("high")),
        ("controller", s("factory-controller")),
        ("controller_version", s("0.1.0")),
        ("language", s("rust")),
        ("issue_kind", s("puzzle")),
        ("issue_id", s("day-01")),
        ("role", s("solver")),
        ("started_at", s("2026-12-01T21:00:00Z")),
        ("ended_at", s("2026-12-01T21:10:00Z")),
        ("wall_seconds", "600.0".into()),
        ("model_seconds", "420.5".into()),
        ("queue_wait_seconds", "12.0".into()),
        ("tokens_input", "1200".into()),
        ("tokens_cached", "800".into()),
        ("tokens_output", "300".into()),
        ("tokens_reasoning", "50".into()),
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
    ]
}

fn record_json(f: &[(&str, String)]) -> String {
    let body: Vec<String> = f.iter().map(|(k, v)| format!("\"{k}\":{v}")).collect();
    format!("{{{}}}", body.join(","))
}

#[test]
fn record_parses_and_round_trips() {
    let line = record_json(&fields());
    let r = RunRecord::from_jsonl(&line).expect("valid record");
    assert_eq!(r.rig, "A");
    assert_eq!(r.role, "solver");
    assert_eq!(r.mode, "live");
    assert_eq!(r.tokens_input, 1200);
    assert_eq!(r.tokens_cached, 800);
    assert_eq!(r.tokens_output, 300);
    assert_eq!(r.tokens_reasoning, 50);
    let out = r.to_jsonl();
    assert!(!out.contains('\n'), "a JSONL row is one line");
    assert_eq!(RunRecord::from_jsonl(&out).unwrap(), r);
}

#[test]
fn record_optional_fields_may_be_absent_or_null() {
    let opt = ["queue_wait_seconds", "answer", "verdict"];
    let absent: Vec<_> = fields().into_iter().filter(|(k, _)| !opt.contains(k)).collect();
    let r = RunRecord::from_jsonl(&record_json(&absent)).expect("optional fields absent");
    assert_eq!(RunRecord::from_jsonl(&r.to_jsonl()).unwrap(), r);
    let nulled: Vec<_> = fields()
        .into_iter()
        .map(|(k, v)| if opt.contains(&k) { (k, "null".to_string()) } else { (k, v) })
        .collect();
    let r2 = RunRecord::from_jsonl(&record_json(&nulled)).expect("optional fields null");
    assert_eq!(r2, r);
}

#[test]
fn record_rejects_each_missing_required_field() {
    for key in REQUIRED {
        let f: Vec<_> = fields().into_iter().filter(|(k, _)| k != key).collect();
        assert!(RunRecord::from_jsonl(&record_json(&f)).is_err(), "missing {key} accepted");
    }
}

#[test]
fn record_rejects_unknown_field_bad_enums_and_bad_json() {
    let mut f = fields();
    f.push(("surprise", "1".into()));
    assert!(RunRecord::from_jsonl(&record_json(&f)).is_err(), "unknown field");

    for (key, bad) in [("mode", "\"sometimes\""), ("role", "\"referee\""), ("issue_kind", "\"poem\"")] {
        let f: Vec<_> = fields().into_iter().map(|(k, v)| if k == key { (k, bad.to_string()) } else { (k, v) }).collect();
        assert!(RunRecord::from_jsonl(&record_json(&f)).is_err(), "{key}={bad} accepted");
    }
    let f: Vec<_> = fields()
        .into_iter()
        .map(|(k, v)| if k == "tokens_input" { (k, "\"many\"".to_string()) } else { (k, v) })
        .collect();
    assert!(RunRecord::from_jsonl(&record_json(&f)).is_err(), "string for a count");
    assert!(RunRecord::from_jsonl("not json").is_err());
}

#[test]
fn record_accepts_backfill_and_validator_roles() {
    let f: Vec<_> = fields()
        .into_iter()
        .map(|(k, v)| match k {
            "mode" => (k, "\"backfill\"".to_string()),
            "role" => (k, "\"validator\"".to_string()),
            "issue_kind" => (k, "\"build\"".to_string()),
            _ => (k, v),
        })
        .collect();
    let r = RunRecord::from_jsonl(&record_json(&f)).unwrap();
    assert_eq!(r.mode, "backfill");
    assert_eq!(r.role, "validator");
}
