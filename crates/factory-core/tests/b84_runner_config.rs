//! Acceptance tests for B-84's `runner` key of a rig in `config/rigs.toml` (docs/line-backlogs.md
//! 2.13 step 1 and section 5's B-84): a rig entry may say `runner = "line"`, which hands the line
//! to its runner, `af-line` (B-82): the pass gives the rig no seat (b84_pass.rs in the controller
//! crate). The live config moves rig G to its runner, and no other line yet.
//!
//! API assumed, in `factory_core::rigs`:
//!
//! * `RigConfig::runner(&self, rig: &str) -> Option<&str>`: `Some("line")` for a rig whose entry
//!   says `runner = "line"`, `None` for a rig run by the pass (no `runner` key) and for a name the
//!   config does not hold. The key may stand beside a class, an inline harness and model, `host`
//!   and `units`; the rig stays one of `RigConfig::rigs`.
//! * `"line"` is the only value: any other string is an error whose message names `runner`, and a
//!   value that is not a string is an error.
//! * `RigConfig::render` writes the key back, so a rendered config parses to the same runners.

use std::path::Path;

use factory_core::RigConfig;

const RIGS: &str = "[rigs]
rig-c = { harness = \"pi\", model = \"coder\", provider = \"litellm\" }
rig-d = { class = \"pi-coder\", provider = \"litellm\" }
rig-g = { class = \"omp-qwen\", provider = \"llama\", host = \"bladerunner\", runner = \"line\" }
";

#[test]
fn a_rig_may_be_run_by_its_line_and_every_other_rig_is_run_by_the_pass() {
    let c = RigConfig::parse(RIGS).unwrap_or_else(|e| panic!("a rig with runner = \"line\" parses: {e}"));
    assert_eq!(c.runner("rig-g"), Some("line"));
    assert_eq!(c.runner("rig-c"), None);
    assert_eq!(c.runner("rig-d"), None);
    assert_eq!(c.runner("rig-x"), None, "a rig the config does not hold");
    let names: Vec<&str> = c.rigs.iter().map(|r| r.name.as_str()).collect();
    assert_eq!(names, ["rig-c", "rig-d", "rig-g"], "a line-run rig is still a rig");
    assert_eq!(c.host("rig-g"), Some("bladerunner"), "its other keys are kept");
    assert_eq!(c.class("rig-g"), Some("omp-qwen"));
}

#[test]
fn an_inline_rig_with_units_may_be_run_by_its_line_too() {
    let text = "{ rigs = { rig-g = { harness = \"omp\", model = \"m\", provider = \"llama\", host = \"bladerunner\", units = [\"plan\", \"build\"], runner = \"line\" } } }";
    let c = RigConfig::parse(text).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(c.runner("rig-g"), Some("line"));
    assert_eq!(c.units("rig-g").map(<[String]>::len), Some(2));
}

#[test]
fn the_runner_is_rendered_back() {
    let c = RigConfig::parse(RIGS).unwrap();
    let text = c.render();
    // `host = "bladerunner"` also holds the word, so count the key itself.
    assert_eq!(text.matches("runner =").count(), 1, "{text}");
    let again = RigConfig::parse(&text).unwrap_or_else(|e| panic!("{e}\n{text}"));
    assert_eq!(again.runner("rig-g"), Some("line"));
    assert_eq!(again.runner("rig-c"), None);
}

#[test]
fn any_runner_but_line_is_refused() {
    RigConfig::parse(RIGS).unwrap_or_else(|e| panic!("the control: runner = \"line\" parses: {e}"));
    for bad in ["\"pass\"", "\"lines\"", "\"Line\"", "\"\""] {
        let text = RIGS.replace("runner = \"line\"", &format!("runner = {bad}"));
        let e = RigConfig::parse(&text).map(|_| ()).expect_err(&format!("runner = {bad} is refused"));
        assert!(e.to_string().contains("runner"), "the error names the key: {e}");
    }
    let text = RIGS.replace("runner = \"line\"", "runner = 1");
    assert!(RigConfig::parse(&text).is_err(), "runner = 1 is refused");
}

#[test]
fn the_live_config_runs_line_g_on_its_runner_and_every_other_line_on_the_pass() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../config/rigs.toml");
    let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let c = RigConfig::parse(&text).unwrap_or_else(|e| panic!("the live config parses: {e}"));
    assert_eq!(c.runner("rig-g"), Some("line"), "rig G moves to its runner");
    for r in c.rigs.iter().filter(|r| r.name != "rig-g") {
        assert_eq!(c.runner(&r.name), None, "{} stays on the pass until its own step", r.name);
    }
}
