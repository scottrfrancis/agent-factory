//! Acceptance tests for B-52 (docs/plan.md#explainer): the explainer runs on Claude Fable 5.2, and
//! its prompt and coverage check add the design problem and how the rigs differ. Standard
//! library and `controller` only.
//!
//! The spec names no new Rust items. These tests use the existing ones and fix how the spec's
//! words read:
//!
//! - The explainer role of the fixture configuration names a class on `claude-fable-5-2` (B-88:
//!   the model is configuration, not `explainer::MODEL`), and the rig the role gives, the
//!   container's `--model` and the row's `model` say the same.
//! - `explainer::container_command(model, ..)` carries `--model claude-fable-5-2` (two adjacent
//!   arguments) and `ANTHROPIC_API_KEY=<key>`. Nothing else about how the container starts is
//!   pinned, since B-51 changes it.
//! - `explainer::run_row(rig, prices, ctx, stream)` prices the row from the Fable entry of the config.
//! - The prompt's record section (from `## The decision record` to `## The chapter`) asks for a
//!   `Design problem` heading after the `Plan check`. Its chapter section (from `## The chapter`)
//!   asks for `The design problem` before the principle is taught, and for `How the rigs differ`
//!   after it. The Part 2 prompt carries all of that too.
//! - `check_coverage` requires, in every decision record, a heading `Design problem` (any
//!   level, any case), and in each part's section of the chapter, up to the part checked,
//!   headings `The design problem` and `How the rigs differ` (any level, any case). A missing
//!   chapter heading is reported in a line naming the heading and the part, such as `Part 2`; a
//!   missing record heading in a line naming the heading and the rig.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

use controller::explainer::{check_coverage, container_command, prompt, prompt_in, run_row};
use controller::usage::{Prices, RunContext};
use factory_core::classes::Classes;
use factory_core::{Rig, RigConfig};

static N: AtomicUsize = AtomicUsize::new(0);

fn tmp() -> PathBuf {
    let p = std::env::temp_dir().join(format!("b52-{}-{}", std::process::id(), N.fetch_add(1, Ordering::SeqCst)));
    let _ = fs::remove_dir_all(&p);
    fs::create_dir_all(&p).unwrap();
    p
}

fn write(root: &Path, rel: &str, text: &str) {
    let p = root.join(rel);
    fs::create_dir_all(p.parent().unwrap()).unwrap();
    fs::write(p, text).unwrap();
}

fn any(problems: &[String], needles: &[&str]) -> bool {
    problems.iter().any(|p| needles.iter().all(|n| p.contains(n)))
}

// ---- the model ----------------------------------------------------------------------------

#[test]
fn the_explainers_model_is_claude_fable_5_2() {
    assert_eq!(explainer_rig().model, "claude-fable-5-2");
}

/// The explainer's rig, from the role `explainer` of the fixture configuration: Claude Code on Fable 5.2.
fn explainer_rig() -> Rig {
    let rigs = RigConfig::parse(
        "[rigs]\nrig-a = { harness = \"pi\", model = \"coder\", provider = \"litellm\" }\n\n[roles]\nexplainer = { class = \"claude-code-fable\", provider = \"anthropic\", key = \"LITELLM_KEY_EXPLAINER\" }\n",
    )
    .unwrap();
    let classes = Classes::parse("[images]\nclaude-code = \"af-puzzle:stage0\"\n\n[classes]\nclaude-code-fable = { harness = \"claude-code\", model = \"claude-fable-5-2\" }\n").unwrap();
    rigs.role_rig("explainer", &classes).unwrap()
}

#[test]
fn the_container_starts_claude_code_on_fable_with_the_explainers_key() {
    let argv = container_command(
        &explainer_rig().model,
        "af-explainer:test",
        "explainer-1",
        "rignet",
        "sk-explainer-made-up",
        "http://proxy:4000",
        Path::new("/ev"),
        Path::new("/out"),
        Path::new("/run/prompt.md"),
    );
    // B-51 runs Claude Code inside one `sh -c '...'` argument, so the model is checked on the joined line.
    let line = argv.join(" ");
    assert!(line.contains("--model claude-fable-5-2"), "no `--model claude-fable-5-2` in {argv:?}");
    assert!(!line.contains("claude-sonnet-5-5"), "Sonnet is still named in {argv:?}");
    assert!(argv.iter().any(|a| a == "ANTHROPIC_API_KEY=sk-explainer-made-up"), "the key is not passed in {argv:?}");
}

// ---- the row ------------------------------------------------------------------------------

const YAML: &str = "model_list:
  - model_name: claude-fable-5-2
    litellm_params:
      model: anthropic/claude-fable-5-2
    model_info:
      input_cost_per_token: 0.000008
      output_cost_per_token: 0.00004
      cache_read_input_token_cost: 0.0000002
      cache_creation_input_token_cost: 0.00001

  - model_name: claude-sonnet-5-5
    litellm_params:
      model: anthropic/claude-sonnet-5-5
    model_info:
      input_cost_per_token: 0.000002
      output_cost_per_token: 0.00001
      cache_read_input_token_cost: 0.0000001
      cache_creation_input_token_cost: 0.0000025
";

fn ctx() -> RunContext {
    RunContext {
        harness_version: "1.0.0".into(),
        controller_version: "0.1.0".into(),
        language: "rust".into(),
        issue_kind: "puzzle".into(),
        issue_id: "day-01".into(),
        role: "explainer".into(),
        started_at: "2026-12-06T05:00:00Z".into(),
        ended_at: "2026-12-06T05:10:00Z".into(),
        mode: "live".into(),
    }
}

#[test]
fn the_explainers_row_names_fable_and_is_priced_at_fables_prices() {
    let prices = Prices::from_litellm_yaml(YAML).unwrap();
    let stream = r#"{"type":"result","subtype":"success","duration_api_ms":4000,"usage":{"input_tokens":1000,"cache_creation_input_tokens":200,"cache_read_input_tokens":30000,"output_tokens":8000}}
"#;
    let row = run_row(&explainer_rig(), &prices, &ctx(), stream).unwrap();
    assert_eq!(row.rig, "explainer");
    assert_eq!(row.model, "claude-fable-5-2");
    let want = 1000.0 * 8e-6 + 8000.0 * 4e-5 + 30000.0 * 2e-7 + 200.0 * 1e-5;
    assert!((row.cost_usd - want).abs() < 1e-9, "cost {} is not {want} (Fable at $8, $40, $0.20 and $10 per million)", row.cost_usd);
}

// ---- the prompt ---------------------------------------------------------------------------

fn section<'a>(p: &'a str, from: &str, to: Option<&str>) -> &'a str {
    let start = p.find(from).unwrap_or_else(|| panic!("no {from:?} in the prompt:\n{p}"));
    let rest = &p[start..];
    match to {
        Some(t) => &rest[..rest.find(t).unwrap_or_else(|| panic!("no {t:?} after {from:?}"))],
        None => rest,
    }
}

fn check_prompt(p: &str) {
    let record = section(p, "## The decision record", Some("## The chapter"));
    let at = record.find("Design problem").unwrap_or_else(|| panic!("the record section never names `Design problem`:\n{record}"));
    let plan_check = record.find("Plan check").expect("the record section names the plan check");
    assert!(plan_check < at, "`Design problem` is not asked for after the plan check");
    assert!(record.to_lowercase().contains("forces"), "the design problem's forces are not asked for");
    assert!(record.to_lowercase().contains("options"), "the options the rig saw are not asked for");

    let chapter = section(p, "## The chapter", None);
    let problem = chapter
        .find("The design problem")
        .unwrap_or_else(|| panic!("the chapter section never names `The design problem`:\n{chapter}"));
    let principle = chapter.to_lowercase().find("principle").expect("the chapter section teaches the principle");
    assert!(problem < principle, "`The design problem` must come before the principle in the chapter instructions");
    let differ = chapter
        .find("How the rigs differ")
        .unwrap_or_else(|| panic!("the chapter section never names `How the rigs differ`:\n{chapter}"));
    assert!(problem < differ, "`How the rigs differ` must come after `The design problem`");
}

#[test]
fn the_part_one_prompt_asks_for_the_design_problem_and_how_the_rigs_differ() {
    check_prompt(&prompt_in("2026", 3, 1, &["alpha", "beta"]));
    check_prompt(&prompt(3, 1, &["alpha", "beta"]));
}

#[test]
fn the_part_two_prompt_asks_for_them_too() {
    check_prompt(&prompt_in("2026", 3, 2, &["alpha", "beta"]));
    check_prompt(&prompt(3, 2, &["alpha", "beta"]));
}

// ---- the coverage check -------------------------------------------------------------------

const RIGS: [&str; 2] = ["alpha", "beta"];

fn decision(skip_design_problem: bool) -> String {
    let mut s = String::from("---\nprinciple: \"selection\"\ncategory: sorting and selection\ncatalog_version: 1\n---\n\n# Decision record\n");
    if !skip_design_problem {
        s.push_str("\n## Design problem\n\nThe rig framed it as a selection over a large input (`T2`).\n");
    }
    for h in ["Cues", "Design decisions", "Alternatives", "Departures", "Tests and self-test", "Limits"] {
        s.push_str(&format!("\n## {h}\n\nThe rig read the text (`T2`) and built it (`src/main.rs:2`).\n"));
    }
    s
}

fn mermaid(n: usize) -> String {
    (0..n).map(|i| format!("```mermaid\nflowchart TD\n  A{i} --> B{i}\n```\n\n")).collect()
}

/// One part's section, `Part N`, with the headings left out on request.
fn part(n: u8, design_problem: bool, differ: bool) -> String {
    let mut s = format!("## Part {n}\n\n");
    if design_problem {
        s.push_str("### The design problem\n\nThe forces and the realistic designs.\n\n");
    }
    s.push_str("### The principle\n\nSelection, taught in general.\n\n");
    s.push_str(&mermaid(2));
    if differ {
        s.push_str("### How the rigs differ\n\nThe rigs split at the data structure.\n\n");
    }
    s
}

fn repo(chapter: &str, skip_design_problem_in: Option<&str>) -> PathBuf {
    let root = tmp();
    for rig in RIGS {
        let d = format!("2026/rigs/{rig}/day-03");
        write(&root, &format!("{d}/DECISION.md"), &decision(skip_design_problem_in == Some(rig)));
        write(&root, &format!("{d}/TRANSCRIPT.md"), "# Transcript\n\nT1 text\n\nT2 call\n");
        write(&root, &format!("{d}/src/main.rs"), "fn main() {\n    let x = 1;\n}\n");
    }
    write(&root, "2026/book/README.md", "# Book\n");
    write(&root, "2026/book/day-03.md", &format!("# Day 3\n\n{chapter}"));
    root
}

#[test]
fn a_record_and_section_with_all_three_headings_pass_coverage() {
    let root = repo(&part(1, true, true), None);
    assert_eq!(check_coverage(&root, 2026, 3, 1, &RIGS), Vec::<String>::new());
    let root = repo(&(part(1, true, true) + &part(2, true, true)), None);
    assert_eq!(check_coverage(&root, 2026, 3, 2, &RIGS), Vec::<String>::new());
}

#[test]
fn a_decision_record_without_design_problem_fails_coverage() {
    let root = repo(&part(1, true, true), Some("beta"));
    let problems = check_coverage(&root, 2026, 3, 1, &RIGS);
    assert!(any(&problems, &["beta", "Design problem"]), "not reported: {problems:?}");
    assert!(!any(&problems, &["alpha"]), "alpha's record is complete: {problems:?}");
}

#[test]
fn a_part_section_without_the_design_problem_fails_coverage() {
    let root = repo(&part(1, false, true), None);
    let problems = check_coverage(&root, 2026, 3, 1, &RIGS);
    assert!(any(&problems, &["The design problem", "Part 1"]), "not reported: {problems:?}");
}

#[test]
fn a_part_section_without_how_the_rigs_differ_fails_coverage() {
    let root = repo(&part(1, true, false), None);
    let problems = check_coverage(&root, 2026, 3, 1, &RIGS);
    assert!(any(&problems, &["How the rigs differ", "Part 1"]), "not reported: {problems:?}");
}

#[test]
fn part_two_needs_its_own_headings_and_part_ones_do_not_count() {
    let root = repo(&(part(1, true, true) + &part(2, false, false)), None);
    let problems = check_coverage(&root, 2026, 3, 2, &RIGS);
    assert!(any(&problems, &["The design problem", "Part 2"]), "{problems:?}");
    assert!(any(&problems, &["How the rigs differ", "Part 2"]), "{problems:?}");
    assert_eq!(check_coverage(&root, 2026, 3, 1, &RIGS), Vec::<String>::new(), "a Part 2 gap is not asked about on part 1");
}
