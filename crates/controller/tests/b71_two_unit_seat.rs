//! Acceptance tests for B-71, a remote seat as two units in series (docs/plan.md#line-g-on-bladerunner14):
//! a plan unit with its own settings, then a build unit, `PLAN.md` the hand-off. The real
//! `af-remote` runs against the fake laptop of tests/b68_common, whose fake `docker` these tests
//! patch (see `unit_docker`) so that each rig container is told apart, keeps its own copies of what
//! it saw, and runs a script of the test's (`unit1.sh` for the plan unit, `unit2.sh` for the build
//! unit) in the workspace. The real `controller` runs a G seat as in b65_server_config.rs.
//!
//! The spec's words are read as follows, and these tests fix them:
//!
//! * `config/rigs.toml`: `units = ["plan", "build"]` beside `host = "bladerunner"` is accepted by
//!   `RigConfig::parse`; `units` on a rig without that host, or any other value, is an error. The
//!   checks that read model and prompt files (`[plan]` with `wall_seconds`, `prompts/user/
//!   <harness>-plan.md` and `-build.md`) are the controller's: a pass with such a rig and a model
//!   that lacks them seats nothing, and says why on standard error or in `logs/controller.log`.
//! * Bundle of a two-unit seat: the five members as now (`prompt.md` and `layers` are the build
//!   unit's) and a sixth, `plan/`, holding `plan/prompt.md` and `plan/layers/`. Each unit's
//!   `layers` holds `append-system-prompt.md` (the adapters, the same bytes in both) and the
//!   recipe as `AGENTS.md` and `CLAUDE.md`: `plan/layers` the bytes of `prompts/recipe/plan.md`,
//!   `layers` those of `prompts/recipe/build.md`. `seat.json` gains `"plan": {"thinking",
//!   "wall_seconds", "server", "omp"}` beside the build unit's own fields. `server` and `omp` are
//!   optional in it as in the seat's own. In `af-remote`, the unit sees its recipe as `/work/
//!   AGENTS.md` or as `/layers/AGENTS.md`; the tests accept either.
//! * Units' containers: each is a `docker run` of the rig image with `--workdir /work`, started
//!   in order. A unit's omp settings are visible as its `--tools`, `--thinking` and `--max-time`
//!   and as the `models.yml` it was given; its server settings as the model container's argv.
//! * `af_unit`: the line printed between the units' events is exactly `{"type":"af_unit",
//!   "unit":"build","plan_md":<bool>,"restored":<n>}`. With no `PLAN.md` the line may still be
//!   printed, with `plan_md` false; the build unit does not run either way.
//! * `restored` counts the files put back or deleted: two added and one changed here (the
//!   directories of `work` are not counted, and the tests add none).
//! * `times.json` (the tar `collect` returns) gains `"units": [{"name":"plan","started_at":..,
//!   "ended_at":..}, {"name":"build",..}]`; a reader that spells the keys `start` and `end` is
//!   accepted. The controller's row carries the list, each entry with a key that holds `wall` in
//!   its name, and a `units` of `plan,build` (a string anywhere in the row), and for a seat that
//!   has no plan a string `no plan` anywhere in the row.
//! * The build unit's wall limit is the seat's less the time the plan unit and the restart took:
//!   omp's `--max-time` of the build unit is below the seat's `wall_seconds` by at least the
//!   plan unit's measured seconds and by no more than that and a restart's few seconds.
//!
//! A test that needs the new behaviour first checks the valid two-unit seat runs, so a refusal or
//! a missing feature fails on its own assertion and not on an unknown field.

#![allow(dead_code)]

mod b68_common;

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::time::{Duration, Instant};

use b68_common::*;
use controller::prompts::render_user;
use factory_core::{PuzzleIssue, RigConfig};
use serde_json::{Value, json};

const NAME: &str = "seat-b71";
const HOST: &str = "bladerunner14.test";
const HASAMI: &str = "hasami-scootersoft";
const DATA: &str = "agent-factory-data";
const FACTORY: &str = "agent-factory";
const WALL: u64 = 900;

const PLAN_RECIPE: &str = include_str!("../../../prompts/recipe/plan.md");
const BUILD_RECIPE: &str = include_str!("../../../prompts/recipe/build.md");
const OMP_PLAN_USER: &str = include_str!("../../../prompts/user/omp-plan.md");
const OMP_BUILD_USER: &str = include_str!("../../../prompts/user/omp-build.md");

// ---- the config ------------------------------------------------------------------------------------

fn rigs_with(rig_g: &str) -> String {
    format!(
        "{{\n  rigs = {{\n    rig-a = {{ harness = \"claude-code\", model = \"claude-opus-5-5\", provider = \"anthropic\" }},\n    rig-g = {{ {rig_g} }},\n  }},\n}}"
    )
}

const G_ONE: &str = r#"harness = "omp", model = "qwen3.6-35b-a3b-mtp", provider = "llama", host = "bladerunner""#;
const G_TWO: &str = r#"harness = "omp", model = "qwen3.6-35b-a3b-mtp", provider = "llama", host = "bladerunner", units = ["plan", "build"]"#;

#[test]
fn a_bladerunner_rig_may_name_its_two_units() {
    // The control: a rig with no `units` parses today, so the failure below is the new key's.
    assert!(RigConfig::parse(&rigs_with(G_ONE)).is_ok());
    let cfg = RigConfig::parse(&rigs_with(G_TWO)).unwrap_or_else(|e| panic!("units = [\"plan\", \"build\"] on a bladerunner rig is accepted: {e}"));
    assert_eq!(cfg.rigs.len(), 2, "both rigs are read");
    assert_eq!(cfg.host("rig-g"), Some("bladerunner"));
    // The document form reads the same.
    let doc = "[rigs.rig-g]\nharness = \"omp\"\nmodel = \"m\"\nprovider = \"llama\"\nhost = \"bladerunner\"\nunits = [\"plan\", \"build\"]\n";
    assert!(RigConfig::parse(doc).is_ok(), "the document form takes units too");
}

#[test]
fn units_on_a_rig_that_runs_on_dev_make_the_file_invalid() {
    assert!(RigConfig::parse(&rigs_with(G_TWO)).is_ok(), "the control: the same units on a bladerunner rig are accepted");
    let dev = r#"harness = "omp", model = "qwen3.6-35b-a3b-mtp", provider = "llama", units = ["plan", "build"]"#;
    let e = RigConfig::parse(&rigs_with(dev)).expect_err("units on a rig with no host is invalid");
    assert!(e.to_string().to_lowercase().contains("units"), "the error names units: {e}");
    let other = r#"harness = "omp", model = "m", provider = "llama", host = "somewhere-else", units = ["plan", "build"]"#;
    assert!(RigConfig::parse(&rigs_with(other)).is_err(), "nor on a host that is not bladerunner");
}

#[test]
fn any_other_units_value_makes_the_file_invalid() {
    assert!(RigConfig::parse(&rigs_with(G_TWO)).is_ok(), "the control: [plan, build] is accepted");
    let head = r#"harness = "omp", model = "m", provider = "llama", host = "bladerunner""#;
    for bad in [
        r#"["build"]"#,
        r#"["plan"]"#,
        r#"["build", "plan"]"#,
        r#"["plan", "build", "build"]"#,
        r#"["plan", "review"]"#,
        r#""plan,build""#,
        "7",
        r#"["plan", 1]"#,
    ] {
        let rig = format!("{head}, units = {bad}");
        assert!(RigConfig::parse(&rigs_with(&rig)).is_err(), "units = {bad} is invalid");
    }
}

// ---- the laptop, patched ---------------------------------------------------------------------------

/// The fake laptop `docker` of b68_common with three changes, each a splice into the script:
/// every rig container is counted (`unitn`) and keeps its own copies, `X.uK`, of what it saw:
/// `rig-stdin`, `models` (yml), `overlay` (yml), the work listing (`work-files`), `saw-lib`, the
/// recipe it found as `work-agents`, `work-claude`, `layers-agents`, `layers-claude` and
/// `layers-append`; the stream it prints is `stream.K.jsonl` when the test wrote one; and what it
/// does to the workspace is `unitK.sh` (run with `WS` and `F` set) instead of the base script's
/// crate, which stays when the file `nobase.K` is absent.
fn unit_docker() -> String {
    let base = include_str!("b68_common/fake-laptop-docker.sh").to_string();
    let splice = |text: String, at: &str, with: &str| {
        assert_eq!(text.matches(at).count(), 1, "the fake docker holds {at:?} once");
        text.replace(at, with)
    };
    let seen = r#"cat > $F/rig-stdin.$name
k=$(cat $F/unitn 2>/dev/null || echo 0); k=$((k + 1)); echo $k > $F/unitn
cp $F/rig-stdin.$name $F/rig-stdin.u$k
[ -f "$omp/agent/models.yml" ] && cp "$omp/agent/models.yml" $F/models.u$k
[ -f "$omp/config.yml" ] && cp "$omp/config.yml" $F/overlay.u$k
(cd "$ws" && find . -type f | sed 's|^\./||' | sort) > $F/work-files.u$k
[ -f "$ws/src/lib.rs" ] && cp "$ws/src/lib.rs" $F/saw-lib.u$k
[ -f "$ws/AGENTS.md" ] && cp "$ws/AGENTS.md" $F/work-agents.u$k
[ -f "$ws/CLAUDE.md" ] && cp "$ws/CLAUDE.md" $F/work-claude.u$k
[ -n "$layers" ] && [ -f "$layers/AGENTS.md" ] && cp "$layers/AGENTS.md" $F/layers-agents.u$k
[ -n "$layers" ] && [ -f "$layers/CLAUDE.md" ] && cp "$layers/CLAUDE.md" $F/layers-claude.u$k
[ -n "$layers" ] && [ -f "$layers/append-system-prompt.md" ] && cp "$layers/append-system-prompt.md" $F/layers-append.u$k
if [ -f $F/stream.$k.jsonl ]; then cp $F/stream.$k.jsonl $F/stream.cur; else cp $F/stream.jsonl $F/stream.cur; fi
"#;
    let text = splice(base, "cat > $F/rig-stdin.$name\n", seen);
    let text = splice(text, "done < $F/stream.jsonl\n", "done < $F/stream.cur\n");
    let text = splice(
        text,
        "    mkdir -p \"$ws/day05/src\"\n",
        "    [ -f $F/unit$k.sh ] && WS=\"$ws\" F=\"$F\" sh $F/unit$k.sh\n    if [ ! -f $F/nobase.$k ]; then\n    mkdir -p \"$ws/day05/src\"\n",
    );
    splice(text, "    chmod +x \"$ws/solution.sh\"\n", "    chmod +x \"$ws/solution.sh\"\n    fi\n")
}

fn patch_docker(lap: &Laptop) {
    let f = lap.f.display().to_string();
    install(&lap.bin.join("docker"), &unit_docker(), &[("__F__", f.as_str())]);
}

const PLAN_STREAM: [&str; 6] = [
    r#"{"type":"session","version":3,"id":"s-plan","cwd":"/work"}"#,
    r#"{"type":"agent_start"}"#,
    r#"{"type":"turn_start"}"#,
    r#"{"type":"message_end","message":{"role":"assistant","content":[{"type":"text","text":"Writing the plan."}],"usage":{"input":10,"output":5,"cacheRead":0,"cacheWrite":0,"totalTokens":15}}}"#,
    r#"{"type":"turn_end"}"#,
    r#"{"type":"agent_end"}"#,
];

const BUILD_STREAM: [&str; 6] = [
    r#"{"type":"session","version":3,"id":"s-build","cwd":"/work"}"#,
    r#"{"type":"agent_start"}"#,
    r#"{"type":"turn_start"}"#,
    r#"{"type":"message_end","message":{"role":"assistant","content":[{"type":"text","text":"Building from the plan."}],"usage":{"input":20,"output":7,"cacheRead":0,"cacheWrite":0,"totalTokens":27}}}"#,
    r#"{"type":"turn_end"}"#,
    r#"{"type":"agent_end"}"#,
];

/// What the plan unit does to the workspace: changes `src/lib.rs`, adds two files and writes
/// `PLAN.md` and `TESTS.md`. It sleeps first when the test asked it to.
const PLAN_SCRIPT: &str = r#"[ -f $F/plan-sleep ] && sleep "$(cat $F/plan-sleep)"
echo plan-edit > "$WS/src/lib.rs"
echo scratch > "$WS/SCRATCH.txt"
echo extra > "$WS/EXTRA.txt"
printf 'the plan\n' > "$WS/PLAN.md"
printf 'the tests\n' > "$WS/TESTS.md"
"#;

/// A plan unit that adds and changes files but writes no `PLAN.md`.
const NO_PLAN_SCRIPT: &str = r#"echo plan-edit > "$WS/src/lib.rs"
echo scratch > "$WS/SCRATCH.txt"
"#;

const BUILD_SCRIPT: &str = "echo built > \"$WS/BUILT.txt\"\n";

fn laptop(name: &str) -> Laptop {
    let lap = Laptop::new(&tmp(name));
    patch_docker(&lap);
    fs::write(lap.f.join("stream.1.jsonl"), PLAN_STREAM.join("\n") + "\n").unwrap();
    fs::write(lap.f.join("stream.2.jsonl"), BUILD_STREAM.join("\n") + "\n").unwrap();
    fs::write(lap.f.join("unit1.sh"), PLAN_SCRIPT).unwrap();
    fs::write(lap.f.join("unit2.sh"), BUILD_SCRIPT).unwrap();
    lap.control("nobase.1");
    lap.control("nobase.2");
    lap
}

fn text(o: &Output) -> String {
    format!("status {:?}, stdout {:?}, stderr {}", o.status.code(), String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr))
}

fn strs(v: &[&str]) -> Vec<String> {
    v.iter().map(|s| s.to_string()).collect()
}

// ---- a two-unit seat's bundle ----------------------------------------------------------------------

const PLAN_PROMPT: &str = "Plan day 5 part 1.\n";
const BUILD_PROMPT: &str = "Build day 5 part 1 from PLAN.md.\n";
const ORIGINAL_LIB: &str = "original lib\n";
const PLAN_ARGS: [&str; 3] = ["--ctx-size", "32768", "--jinja"];
const BUILD_ARGS: [&str; 3] = ["--ctx-size", "65536", "--jinja"];

fn plan_object() -> Value {
    json!({
        "thinking": "high",
        "wall_seconds": 300,
        "server": { "kind": "llama", "args": PLAN_ARGS },
        "omp": { "context_window": 32768, "tools": ["read", "grep", "write"] },
    })
}

fn two_seat(run: &str, plan: Option<Value>) -> String {
    let mut v = json!({
        "run": run,
        "model": MODEL_ALIAS,
        "thinking": "off",
        "wall_seconds": 600,
        "server": { "kind": "llama", "args": BUILD_ARGS },
        "omp": { "context_window": 65536, "tools": ["read", "edit", "bash"] },
    });
    if let Some(p) = plan {
        v["plan"] = p;
    }
    v.to_string()
}

fn work_entries() -> Vec<Entry> {
    vec![
        dir("work/"),
        file("work/Cargo.toml", "[workspace]\nmembers = []\n"),
        dir("work/src/"),
        file("work/src/lib.rs", ORIGINAL_LIB),
        file("work/notes.txt", "keep\n"),
    ]
}

/// A two-unit bundle: `seat` as given, and the `plan` member unless `plan_member` is false.
fn two_bundle(seat: &str, plan_member: bool) -> Vec<u8> {
    let mut e = vec![file("seat.json", seat), file("prompt.md", BUILD_PROMPT)];
    e.extend(work_entries());
    e.extend([
        dir("puzzle/"),
        file("puzzle/puzzle.md", PUZZLE_TEXT),
        file("puzzle/input.txt", "21\n"),
        dir("layers/"),
        file("layers/append-system-prompt.md", ADAPTER),
        file("layers/AGENTS.md", BUILD_RECIPE),
        file("layers/CLAUDE.md", BUILD_RECIPE),
    ]);
    if plan_member {
        e.extend([
            dir("plan/"),
            file("plan/prompt.md", PLAN_PROMPT),
            dir("plan/layers/"),
            file("plan/layers/append-system-prompt.md", ADAPTER),
            file("plan/layers/AGENTS.md", PLAN_RECIPE),
            file("plan/layers/CLAUDE.md", PLAN_RECIPE),
        ]);
    }
    tar(&e)
}

fn valid_bundle() -> Vec<u8> {
    two_bundle(&two_seat(NAME, Some(plan_object())), true)
}

/// Runs the valid two-unit seat and asserts it ran to the end.
fn ran(lap: &Laptop) -> Output {
    let o = lap.run("run", &valid_bundle());
    assert_eq!(o.status.code(), Some(0), "the valid two-unit seat runs: {}", text(&o));
    o
}

/// Every `docker run` of the laptop.
fn docker_runs(lap: &Laptop) -> Vec<Vec<String>> {
    lap.calls().into_iter().filter(|c| c.first().is_some_and(|w| w == "run")).collect()
}

/// The rig containers' runs, in order: the runs that set the workspace as the working directory.
fn rig_runs(lap: &Laptop) -> Vec<Vec<String>> {
    docker_runs(lap).into_iter().filter(|c| has_pair(c, "--workdir", "/work")).collect()
}

/// The model container's runs, in order.
fn model_runs(lap: &Laptop) -> Vec<Vec<String>> {
    lap.runs_named("af-llama")
}

fn index_of(lap: &Laptop, pred: impl Fn(&[String]) -> bool) -> Vec<usize> {
    lap.calls().iter().enumerate().filter(|(_, c)| pred(c)).map(|(i, _)| i).collect()
}

fn unit_file(lap: &Laptop, name: &str, k: u32) -> Option<String> {
    fs::read_to_string(lap.f.join(format!("{name}.u{k}"))).ok()
}

fn lines(s: &str) -> Vec<String> {
    s.lines().map(String::from).collect()
}

fn lap_squash(s: &str) -> String {
    s.chars().filter(|c| !c.is_whitespace() && *c != '"' && *c != '\'').collect()
}

// ---- af-remote: the plan and the build members -----------------------------------------------------

#[test]
fn a_plan_member_without_a_plan_object_is_refused_before_any_docker_run() {
    let lap = laptop("member-only");
    ran(&lap);
    let lap = laptop("member-only-refused");
    let o = lap.run("run", &two_bundle(&two_seat(NAME, None), true));
    assert_eq!(o.status.code(), Some(2), "a plan member and no plan object is refused: {}", text(&o));
    assert!(o.stdout.is_empty(), "nothing on standard output: {}", text(&o));
    assert!(docker_runs(&lap).is_empty(), "refused before any docker run: {:?}", lap.calls());
    assert!(String::from_utf8_lossy(&o.stderr).contains("plan"), "the note names plan: {}", text(&o));
}

#[test]
fn a_plan_object_without_a_plan_member_is_refused_before_any_docker_run() {
    let lap = laptop("object-only");
    ran(&lap);
    let lap = laptop("object-only-refused");
    let o = lap.run("run", &two_bundle(&two_seat(NAME, Some(plan_object())), false));
    assert_eq!(o.status.code(), Some(2), "a plan object and no plan member is refused: {}", text(&o));
    assert!(o.stdout.is_empty(), "nothing on standard output: {}", text(&o));
    assert!(docker_runs(&lap).is_empty(), "refused before any docker run: {:?}", lap.calls());
    assert!(String::from_utf8_lossy(&o.stderr).contains("plan"), "the note names plan: {}", text(&o));
}

// ---- af-remote: the two containers ----------------------------------------------------------------

#[test]
fn the_plan_units_container_runs_first_with_the_plan_servers_settings_then_the_server_restarts_and_the_build_unit_runs() {
    let lap = laptop("order");
    ran(&lap);
    let rigs = rig_runs(&lap);
    assert_eq!(rigs.len(), 2, "two rig containers, the plan unit's and the build unit's: {:?}", lap.calls());
    let models = model_runs(&lap);
    assert_eq!(models.len(), 2, "the model server started for the plan unit and again for the build unit: {:?}", lap.calls());
    let tail = |argv: &Vec<String>| argv[argv.len() - 3..].to_vec();
    assert_eq!(tail(&models[0]), strs(&PLAN_ARGS), "the first server runs the plan unit's settings: {:?}", models[0]);
    assert_eq!(tail(&models[1]), strs(&BUILD_ARGS), "the second runs the build unit's: {:?}", models[1]);

    let at_model = index_of(&lap, |c| c.first().is_some_and(|w| w == "run") && has_pair(c, "--name", "af-llama"));
    let at_rig = index_of(&lap, |c| c.first().is_some_and(|w| w == "run") && has_pair(c, "--workdir", "/work"));
    let at_rm = index_of(&lap, |c| c.first().is_some_and(|w| matches!(w.as_str(), "rm" | "stop" | "kill")) && c.iter().any(|w| w == "af-llama"));
    assert!(at_model[0] < at_rig[0], "the plan server is up before the plan unit's container: {:?}", lap.calls());
    assert!(
        at_rm.iter().any(|i| *i > at_rig[0] && *i < at_model[1]),
        "the plan server is stopped between the units: {:?}",
        lap.calls()
    );
    assert!(at_rig[0] < at_model[1] && at_model[1] < at_rig[1], "the plan unit, then the restart, then the build unit: {:?}", lap.calls());
    // Each unit reads its own prompt on standard input.
    assert_eq!(unit_file(&lap, "rig-stdin", 1).as_deref(), Some(PLAN_PROMPT), "the plan unit's prompt");
    assert_eq!(unit_file(&lap, "rig-stdin", 2).as_deref(), Some(BUILD_PROMPT), "the build unit's prompt");
}

#[test]
fn each_unit_runs_omp_with_its_own_thinking_tools_wall_and_models_file() {
    let lap = laptop("settings");
    ran(&lap);
    let rigs = rig_runs(&lap);
    assert_eq!(rigs.len(), 2, "{:?}", lap.calls());
    for argv in &rigs {
        assert!(argv.iter().any(|w| w == RIG_IMAGE), "both are rig containers: {argv:?}");
        assert!(has_pair(argv, "--network", "af-g"), "{argv:?}");
    }
    let (plan, build) = (&rigs[0], &rigs[1]);
    assert_eq!(after(plan, "--tools"), Some("read,grep,write"), "the plan unit's tools: {plan:?}");
    assert_eq!(after(build, "--tools"), Some("read,edit,bash"), "the build unit's tools: {build:?}");
    assert_eq!(after(plan, "--thinking"), Some("high"), "the plan unit thinks: {plan:?}");
    assert_eq!(after(build, "--thinking"), Some("off"), "the build unit does not: {build:?}");
    assert_eq!(after(plan, "--max-time"), Some("300"), "the plan unit's wall is the plan object's: {plan:?}");
    let models = |k| lap_squash(&unit_file(&lap, "models", k).unwrap_or_default());
    assert!(models(1).contains("contextWindow:32768"), "the plan unit's models.yml: {}", models(1));
    assert!(models(2).contains("contextWindow:65536"), "the build unit's models.yml: {}", models(2));
}

#[test]
fn each_unit_sees_its_own_recipe_and_adapters() {
    let lap = laptop("layers");
    ran(&lap);
    let seen = |k: u32, which: &str| unit_file(&lap, &format!("work-{which}"), k).or_else(|| unit_file(&lap, &format!("layers-{which}"), k));
    assert_eq!(seen(1, "agents").as_deref(), Some(PLAN_RECIPE), "the plan unit finds recipe/plan.md as AGENTS.md");
    assert_eq!(seen(1, "claude").as_deref(), Some(PLAN_RECIPE), "and as CLAUDE.md");
    assert_eq!(seen(2, "agents").as_deref(), Some(BUILD_RECIPE), "the build unit finds recipe/build.md as AGENTS.md");
    assert_eq!(seen(2, "claude").as_deref(), Some(BUILD_RECIPE), "and as CLAUDE.md");
    assert_eq!(unit_file(&lap, "layers-append", 1).as_deref(), Some(ADAPTER), "the plan unit has the adapters");
    assert_eq!(unit_file(&lap, "layers-append", 2).as_deref(), Some(ADAPTER), "and so does the build unit");
    let rigs = rig_runs(&lap);
    let mounts = |argv: &Vec<String>| all_after(argv, "--mount").iter().map(|m| m.to_string()).collect::<Vec<_>>();
    assert!(mounts(&rigs[0]).iter().any(|m| m.contains("dst=/layers") && m.contains("plan")), "the plan unit mounts the plan member's layers: {:?}", mounts(&rigs[0]));
    assert!(mounts(&rigs[1]).iter().all(|m| !(m.contains("dst=/layers") && m.contains("/plan/"))), "the build unit does not: {:?}", mounts(&rigs[1]));
}

// ---- af-remote: the hand-off -----------------------------------------------------------------------

fn counted(o: &Output) -> Vec<String> {
    lines(&String::from_utf8_lossy(&o.stdout))
}

fn af_unit(out: &[String]) -> Option<(usize, Value)> {
    out.iter().enumerate().find_map(|(i, l)| {
        let v: Value = serde_json::from_str(l).ok()?;
        (v["type"] == "af_unit").then_some((i, v))
    })
}

#[test]
fn what_the_plan_unit_adds_is_deleted_what_it_changes_is_put_back_and_plan_md_and_tests_md_are_kept() {
    let lap = laptop("restore");
    let o = ran(&lap);
    // The plan unit saw the work as sent; the build unit sees it as sent plus PLAN.md and TESTS.md.
    let before = lines(&unit_file(&lap, "work-files", 1).expect("the plan unit ran"));
    let build = lines(&unit_file(&lap, "work-files", 2).expect("the build unit ran"));
    assert!(before.iter().all(|f| f != "PLAN.md"), "the plan unit started without a PLAN.md: {before:?}");
    assert!(build.contains(&"PLAN.md".to_string()) && build.contains(&"TESTS.md".to_string()), "PLAN.md and TESTS.md cross: {build:?}");
    for gone in ["SCRATCH.txt", "EXTRA.txt"] {
        assert!(!build.contains(&gone.to_string()), "{gone}, which the plan unit added, is deleted: {build:?}");
    }
    assert_eq!(unit_file(&lap, "saw-lib", 2).as_deref(), Some(ORIGINAL_LIB), "src/lib.rs, which the plan unit changed, is back as it was");
    assert!(build.contains(&"notes.txt".to_string()) && build.contains(&"Cargo.toml".to_string()), "what the plan unit left alone stays: {build:?}");
    let (_, line) = af_unit(&counted(&o)).unwrap_or_else(|| panic!("an af_unit line: {}", text(&o)));
    assert_eq!(line["restored"], 3, "two paths deleted and one put back: {line}");
    assert_eq!(line["plan_md"], true, "{line}");

    // After the build unit, collect returns the build unit's work: the hand-off and the build.
    let c = lap.run(&format!("collect {NAME}"), b"");
    assert_eq!(c.status.code(), Some(0), "{}", text(&c));
    let members = untar(&c.stdout);
    assert_eq!(member(&members, "work/PLAN.md").as_deref(), Some("the plan\n"), "PLAN.md as the plan unit left it");
    assert_eq!(member(&members, "work/TESTS.md").as_deref(), Some("the tests\n"));
    assert_eq!(member(&members, "work/BUILT.txt").as_deref(), Some("built\n"), "the build unit's own work");
    assert_eq!(member(&members, "work/src/lib.rs").as_deref(), Some(ORIGINAL_LIB));
    assert!(member(&members, "work/EXTRA.txt").is_none() && member(&members, "work/SCRATCH.txt").is_none(), "nothing else crosses");
}

#[test]
fn a_plan_unit_that_writes_no_plan_md_ends_the_seat_without_a_build_unit() {
    let lap = laptop("no-plan");
    fs::write(lap.f.join("unit1.sh"), NO_PLAN_SCRIPT).unwrap();
    // The control: the same seat with a plan runs both units, so the one container below is the rule's.
    {
        let control = laptop("no-plan-control");
        ran(&control);
        assert_eq!(rig_runs(&control).len(), 2, "the control runs the build unit");
    }
    let o = lap.run("run", &valid_bundle());
    assert_eq!(rig_runs(&lap).len(), 1, "only the plan unit's container ran: {}\n{:?}", text(&o), lap.calls());
    assert_eq!(model_runs(&lap).len(), 1, "the model server was not restarted for a build unit: {:?}", lap.calls());
    assert!(unit_file(&lap, "rig-stdin", 2).is_none(), "no build unit read a prompt");
    let out = counted(&o);
    assert_eq!(out[..PLAN_STREAM.len()], PLAN_STREAM.map(String::from), "the plan unit's events reach standard output: {}", text(&o));
    if let Some((_, line)) = af_unit(&out) {
        assert_eq!(line["plan_md"], false, "an af_unit line, if one is printed, says there is no plan: {line}");
    }
    assert!(!out.iter().any(|l| l.contains("Building from the plan")), "no build events: {}", text(&o));
}

#[test]
fn the_af_unit_line_sits_between_the_two_units_events() {
    let lap = laptop("stream");
    let o = ran(&lap);
    let out = counted(&o);
    let want: Vec<String> = PLAN_STREAM
        .iter()
        .map(|s| s.to_string())
        .chain([json!({ "type": "af_unit", "unit": "build", "plan_md": true, "restored": 3 }).to_string()])
        .chain(BUILD_STREAM.iter().map(|s| s.to_string()))
        .collect();
    let (at, line) = af_unit(&out).unwrap_or_else(|| panic!("an af_unit line: {}", text(&o)));
    assert_eq!(at, PLAN_STREAM.len(), "after the plan unit's last event: {out:?}");
    assert_eq!(line, json!({ "type": "af_unit", "unit": "build", "plan_md": true, "restored": 3 }), "exactly these four fields");
    assert_eq!(out.len(), want.len(), "the two units' events and the one line, nothing else: {out:?}");
    assert_eq!(out[..at], PLAN_STREAM.map(String::from), "the plan unit's events as printed");
    assert_eq!(out[at + 1..], BUILD_STREAM.map(String::from), "the build unit's events as printed");
}

#[test]
fn the_build_units_wall_limit_is_the_seats_less_the_time_the_plan_unit_took() {
    let lap = laptop("wall");
    fs::write(lap.f.join("plan-sleep"), "4").unwrap();
    ran(&lap);
    let rigs = rig_runs(&lap);
    assert_eq!(rigs.len(), 2, "{:?}", lap.calls());
    let wall = |argv: &Vec<String>| after(argv, "--max-time").and_then(|s| s.parse::<u64>().ok()).unwrap_or_else(|| panic!("--max-time in {argv:?}"));
    assert_eq!(wall(&rigs[0]), 300, "the plan unit has the plan object's wall");
    let build = wall(&rigs[1]);
    assert!(build <= 600 - 4, "the build unit's limit {build} is the seat's 600 less the plan unit's 4 s or more");
    assert!(build >= 600 - 4 - 30, "and only a restart's seconds less than that: {build}");
}

#[test]
fn times_json_lists_each_unit_with_its_start_and_end() {
    let lap = laptop("times");
    ran(&lap);
    let c = lap.run(&format!("collect {NAME}"), b"");
    assert_eq!(c.status.code(), Some(0), "{}", text(&c));
    let members = untar(&c.stdout);
    let times: Value = serde_json::from_str(&member(&members, "times.json").expect("times.json")).unwrap();
    assert!(times["started_at"].is_number() && times["ended_at"].is_number(), "the seat's own start and end stay: {times}");
    let units = times["units"].as_array().unwrap_or_else(|| panic!("times.json holds a units list: {times}"));
    let names: Vec<&str> = units.iter().map(|u| u["name"].as_str().unwrap_or("")).collect();
    assert_eq!(names, ["plan", "build"], "{times}");
    let at = |u: &Value, a: &str, b: &str| u[a].as_f64().or_else(|| u[b].as_f64()).unwrap_or_else(|| panic!("{a} in {u}"));
    for u in units {
        assert!(at(u, "started_at", "start") <= at(u, "ended_at", "end"), "each unit starts before it ends: {u}");
    }
    assert!(at(&units[0], "ended_at", "end") <= at(&units[1], "started_at", "start"), "the plan unit ends before the build unit starts: {times}");
}

// ---- the controller -------------------------------------------------------------------------------

const DEFAULT_MODEL_TOML: &str = r#"
[omp]
thinking = "off"
context_window = 65536
tools = ["read", "edit", "bash"]

[server]
kind = "llama"
args = ["--ctx-size", "65536", "--jinja"]

[plan]
wall_seconds = 300

[plan.omp]
thinking = "high"
context_window = 32768
tools = ["read", "grep", "write"]

[plan.server]
kind = "llama"
args = ["--ctx-size", "32768", "--jinja"]
"#;

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..").canonicalize().unwrap()
}

fn git(dir: &Path, args: &[&str]) -> String {
    let out = Command::new("git")
        .current_dir(dir)
        .args(["-c", "user.name=t", "-c", "user.email=t@t.invalid"])
        .args(args)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .output()
        .expect("git runs");
    assert!(out.status.success(), "git {args:?}: {}", String::from_utf8_lossy(&out.stderr));
    String::from_utf8_lossy(&out.stdout).trim().to_string()
}

fn jstr(s: &str) -> String {
    serde_json::to_string(s).unwrap()
}

fn copy_dir(from: &Path, to: &Path) {
    let st = Command::new("cp").arg("-R").arg(from).arg(to).status().expect("cp runs");
    assert!(st.success(), "cp -R {} {}", from.display(), to.display());
}

struct World {
    root: PathBuf,
    fake: PathBuf,
    home: PathBuf,
    af: PathBuf,
    cwd: PathBuf,
    lap: Laptop,
}

impl World {
    /// A world whose rig G is `rig_g` in `config/rigs.toml` and whose model has `model_toml`.
    fn new(name: &str, rig_g: &str, model_toml: &str) -> World {
        let rigs = rigs_with(rig_g);
        let root = tmp(name);
        let lap = Laptop::new(&root);
        patch_docker(&lap);
        let fake = lap.f.clone();
        fs::write(fake.join("stream.1.jsonl"), PLAN_STREAM.join("\n") + "\n").unwrap();
        fs::write(fake.join("stream.2.jsonl"), BUILD_STREAM.join("\n") + "\n").unwrap();
        fs::write(fake.join("unit1.sh"), "printf 'the plan\\n' > \"$WS/PLAN.md\"\nprintf 'the tests\\n' > \"$WS/TESTS.md\"\n").unwrap();
        lap.control("nobase.1");
        let (home, af, cwd, remotes) = (root.join("devhome"), root.join("af"), root.join("cwd"), root.join("remotes"));
        for d in [&home, &af, &remotes, &fake.join("bin"), &fake.join("gh"), &home.join(".config/agent-factory"), &af.join("config")] {
            fs::create_dir_all(d).unwrap();
        }
        let (f, r) = (fake.display().to_string(), remotes.display().to_string());
        let subs = [("__F__", f.as_str()), ("__REMOTES__", r.as_str())];
        install(&fake.join("bin/gh"), FAKE_GH, &subs);
        install(&fake.join("bin/docker"), FAKE_DEV_DOCKER, &subs);
        lap.install_ssh(&fake.join("bin"));

        fs::create_dir_all(&cwd).unwrap();
        for d in ["config", "prompts", "images", "docs"] {
            if repo_root().join(d).exists() {
                copy_dir(&repo_root().join(d), &cwd.join(d));
            }
        }
        fs::create_dir_all(cwd.join("config")).unwrap();
        fs::create_dir_all(cwd.join("prompts/model")).unwrap();
        fs::write(cwd.join("config/rigs.toml"), &rigs).unwrap();
        fs::write(cwd.join("prompts/model/qwen3.6-35b-a3b-mtp.md"), ADAPTER).unwrap();
        fs::write(cwd.join("prompts/model/qwen3.6-35b-a3b-mtp.toml"), model_toml).unwrap();
        fs::write(af.join("config/rigs.toml"), &rigs).unwrap();

        for (repo, files) in [
            (DATA, vec![("2026/day-05/input.txt", "21\n"), ("2026/day-06/input.txt", "21\n")]),
            (FACTORY, vec![("config/rigs.toml", rigs.as_str())]),
        ] {
            let seed = root.join(format!("seed-{repo}"));
            fs::create_dir_all(&seed).unwrap();
            git(&seed, &["init", "-q", "-b", "main"]);
            for (file, text) in files {
                let p = seed.join(file);
                fs::create_dir_all(p.parent().unwrap()).unwrap();
                fs::write(&p, text).unwrap();
            }
            git(&seed, &["add", "-A"]);
            git(&seed, &["commit", "-q", "-m", "seed"]);
            let bare = remotes.join(format!("{repo}.git"));
            git(&root, &["init", "-q", "--bare", "-b", "main", &bare.display().to_string()]);
            git(&seed, &["push", "-q", &bare.display().to_string(), "main"]);
            fs::create_dir_all(fake.join("gh").join(repo)).unwrap();
        }
        fs::write(
            home.join(".gitconfig"),
            format!(
                "[user]\n\tname = Controller Test\n\temail = controller@test.invalid\n[init]\n\tdefaultBranch = main\n[safe]\n\tdirectory = *\n[url \"{r}/\"]\n\tinsteadOf = git@github.com:scottrfrancis/\n\tinsteadOf = https://github.com/scottrfrancis/\n\tinsteadOf = ssh://git@github.com/scottrfrancis/\n",
                r = remotes.display()
            ),
        )
        .unwrap();
        let key = root.join("id_dev");
        fs::write(&key, "made-up private key\n").unwrap();
        fs::write(
            home.join(".config/agent-factory/env"),
            format!(
                "LITELLM_KEY_VALIDATOR=key-validator\nLITELLM_KEY_RIG_A=key-rig-a\nAF_REMOTE_KEY={}\nAF_REMOTE_HOST={HOST}\n",
                key.display()
            ),
        )
        .unwrap();
        World { root, fake, home, af, cwd, lap }
    }

    fn issue_dir(&self, n: u64) -> PathBuf {
        self.fake.join("gh").join(DATA).join(n.to_string())
    }

    fn puzzle_issue(&self, day: u8, n: u64) {
        let body = PuzzleIssue {
            day,
            part: 1,
            input: format!("2026/day-{day:02}/input.txt"),
            url: format!("https://adventofcode.com/2026/day/{day}"),
            text: PUZZLE_TEXT.into(),
        }
        .render();
        let d = self.issue_dir(n);
        fs::create_dir_all(&d).unwrap();
        let head = format!(
            "{{\"number\":{n},\"title\":{},\"body\":{},\"state\":\"OPEN\",\"author\":{{\"login\":\"{HASAMI}\"}},\"user\":{{\"login\":\"{HASAMI}\"}},\"labels\":[{{\"name\":\"puzzle\"}}],\"url\":\"https://github.com/scottrfrancis/{DATA}/issues/{n}\",\"createdAt\":\"2026-12-08T05:02:30Z\",\"updatedAt\":\"2026-12-08T05:02:30Z\"",
            jstr(&format!("Day {day}, part 1")),
            jstr(&body)
        );
        fs::write(d.join("head"), head).unwrap();
        fs::write(d.join("state"), "OPEN").unwrap();
        fs::write(d.join("labels"), "puzzle").unwrap();
        fs::write(d.join("flat"), "").unwrap();
        fs::write(d.join("nest"), "").unwrap();
    }

    /// One controller pass; the status is not asserted.
    fn run(&self) -> Output {
        let orig = std::env::var("PATH").unwrap_or_default();
        let (out, err) = (self.root.join("controller.out"), self.root.join("controller.err"));
        let mut child = Command::new(env!("CARGO_BIN_EXE_controller"))
            .current_dir(&self.cwd)
            .env_clear()
            .env("PATH", format!("{}:{orig}", self.fake.join("bin").display()))
            .env("HOME", &self.home)
            .env("AF_HOME", &self.af)
            .env("AF_PART_SECONDS", WALL.to_string())
            .env("GH_TOKEN", "leak-gh-token")
            .stdin(Stdio::null())
            .stdout(fs::File::create(&out).unwrap())
            .stderr(fs::File::create(&err).unwrap())
            .spawn()
            .expect("the controller binary starts");
        let deadline = Instant::now() + Duration::from_secs(240);
        let status = loop {
            if let Some(s) = child.try_wait().unwrap() {
                break s;
            }
            if Instant::now() > deadline {
                let _ = child.kill();
                panic!("the controller pass did not finish in 240 s");
            }
            std::thread::sleep(Duration::from_millis(100));
        };
        Output { status, stdout: fs::read(&out).unwrap_or_default(), stderr: fs::read(&err).unwrap_or_default() }
    }

    /// What the controller said: standard error and its log.
    fn said(&self) -> String {
        format!(
            "{}\n{}",
            fs::read_to_string(self.root.join("controller.err")).unwrap_or_default(),
            fs::read_to_string(self.af.join("logs/controller.log")).unwrap_or_default()
        )
    }

    fn rows(&self) -> Vec<Value> {
        fs::read_to_string(self.af.join("records/puzzle.jsonl"))
            .unwrap_or_default()
            .lines()
            .filter_map(|l| serde_json::from_str(l).ok())
            .collect()
    }

    fn row(&self, rig: &str, n: u64) -> Value {
        self.rows()
            .into_iter()
            .find(|r| r["rig"] == rig && r["issue"] == n && r["role"] == "solver")
            .unwrap_or_else(|| panic!("no row for {rig} on #{n}: {:#?}\n{}", self.rows(), self.said()))
    }

    fn requests(&self) -> Vec<String> {
        fs::read_to_string(self.fake.join("ssh-cmds.log")).unwrap_or_default().lines().map(String::from).collect()
    }

    fn bundles(&self) -> Vec<Vec<(String, u8, Vec<u8>)>> {
        let n: usize = fs::read_to_string(self.fake.join("ssh.n")).ok().and_then(|t| t.trim().parse().ok()).unwrap_or(0);
        (1..=n).map(|i| untar(&fs::read(self.fake.join(format!("bundle.{i}.tar"))).unwrap_or_default())).collect()
    }

    /// Runs a pass and gives rig G's first bundle, asserting that it was seated.
    fn seated(&self) -> Vec<(String, u8, Vec<u8>)> {
        let o = self.run();
        let b = self.bundles();
        assert!(!b.is_empty(), "rig G was seated, as a two-unit seat: {:?}\n{}\n{}", o.status, String::from_utf8_lossy(&o.stderr), self.said());
        b.into_iter().next().unwrap()
    }
}

fn two_world(name: &str) -> World {
    let w = World::new(name, G_TWO, DEFAULT_MODEL_TOML);
    w.puzzle_issue(5, 12);
    w
}

fn seat_of(b: &[(String, u8, Vec<u8>)]) -> Value {
    serde_json::from_str(&member(b, "seat.json").expect("seat.json")).unwrap()
}

fn paths(b: &[(String, u8, Vec<u8>)]) -> BTreeSet<String> {
    b.iter().filter(|(_, f, _)| *f == b'0').map(|(p, _, _)| p.clone()).collect()
}

fn year_of(prompt: &str) -> u16 {
    let at = prompt.find("Advent of Code ").expect("a year follows 'Advent of Code'") + "Advent of Code ".len();
    prompt[at..at + 4].parse().expect("a year")
}

#[test]
fn a_pass_with_a_two_unit_rig_sends_a_bundle_with_the_plan_member_and_the_plan_object() {
    let w = two_world("bundle");
    let b = w.seated();
    let seat = seat_of(&b);
    // The build unit's own fields, as for a one-unit seat.
    assert_eq!(seat["thinking"], "off", "{seat}");
    assert_eq!(seat["server"], json!({ "kind": "llama", "args": ["--ctx-size", "65536", "--jinja"] }), "{seat}");
    assert_eq!(seat["omp"], json!({ "context_window": 65536, "tools": ["read", "edit", "bash"] }), "{seat}");
    // The plan unit's, from the model's [plan] tables, each as the seat's own are.
    assert_eq!(
        seat["plan"],
        json!({
            "thinking": "high",
            "wall_seconds": 300,
            "server": { "kind": "llama", "args": ["--ctx-size", "32768", "--jinja"] },
            "omp": { "context_window": 32768, "tools": ["read", "grep", "write"] },
        }),
        "{seat}"
    );
    // The plan member: the plan unit's prompt and layers.
    let plan_prompt = member(&b, "plan/prompt.md").expect("plan/prompt.md");
    let year = year_of(&plan_prompt);
    assert_eq!(plan_prompt, render_user(OMP_PLAN_USER, year, 5, 1, ""), "the plan user prompt, filled");
    assert_eq!(member(&b, "plan/layers/AGENTS.md").as_deref(), Some(PLAN_RECIPE), "AGENTS.md is recipe/plan.md");
    assert_eq!(member(&b, "plan/layers/CLAUDE.md").as_deref(), Some(PLAN_RECIPE), "CLAUDE.md is recipe/plan.md");
    // Both units append the harness adapter, then the model's, as a one-unit seat does (B-71).
    let mut both = fs::read_to_string(repo_root().join("prompts/harness/omp.md")).unwrap();
    if !both.ends_with('\n') {
        both.push('\n');
    }
    both.push_str(ADAPTER);
    let adapters = member(&b, "plan/layers/append-system-prompt.md").expect("the plan unit's adapters");
    assert_eq!(adapters, both, "the harness and model adapters, as for the build unit");
    // The build unit: the bundle's own prompt and layers, from the second half.
    assert_eq!(member(&b, "prompt.md"), Some(render_user(OMP_BUILD_USER, year, 5, 1, "")), "the build user prompt, filled");
    assert_eq!(member(&b, "layers/AGENTS.md").as_deref(), Some(BUILD_RECIPE), "AGENTS.md is recipe/build.md");
    assert_eq!(member(&b, "layers/CLAUDE.md").as_deref(), Some(BUILD_RECIPE), "CLAUDE.md is recipe/build.md");
    assert_eq!(member(&b, "layers/append-system-prompt.md").as_deref(), Some(both.as_str()));
    for top in ["work", "puzzle"] {
        assert!(b.iter().any(|(p, _, _)| p == top || p.starts_with(&format!("{top}/"))), "{top} is still a member");
    }
}

#[test]
fn a_one_unit_seats_bundle_is_unchanged() {
    let w = World::new("one-unit", G_ONE, DEFAULT_MODEL_TOML);
    w.puzzle_issue(5, 12);
    let b = w.seated();
    let seat = seat_of(&b);
    assert!(seat.get("plan").is_none(), "no plan object without units: {seat}");
    assert!(
        seat.as_object().unwrap().keys().all(|k| ["run", "model", "thinking", "wall_seconds", "harness", "server", "omp"].contains(&k.as_str())),
        "{seat}"
    );
    assert_eq!(seat["thinking"], "off", "the [omp] table's thinking, as before: {seat}");
    assert!(b.iter().all(|(p, _, _)| p != "plan" && !p.starts_with("plan/")), "no plan member: {:?}", paths(&b));
    let layers: Vec<String> = paths(&b).into_iter().filter(|p| p.starts_with("layers/")).collect();
    assert_eq!(layers, ["layers/append-system-prompt.md"], "the layers hold the adapters alone, as before");
    let prompt = member(&b, "prompt.md").expect("prompt.md");
    let year = year_of(&prompt);
    let template = fs::read_to_string(repo_root().join("prompts/user/omp.md")).unwrap();
    assert_eq!(prompt, render_user(&template, year, 5, 1, ""), "the one user prompt, as before");
    let agents = member(&b, "work/AGENTS.md").expect("the recipe in the workspace, as before");
    assert_eq!(agents, format!("{PLAN_RECIPE}{BUILD_RECIPE}"), "recipe/plan.md then recipe/build.md");
    // Only one unit ran: one rig container on the laptop.
    assert_eq!(rig_runs(&w.lap).len(), 1, "{:?}", w.lap.calls());
}

/// Whether `v` holds a string equal to `want` anywhere.
fn holds_string(v: &Value, want: &str) -> bool {
    match v {
        Value::String(s) => s == want,
        Value::Array(a) => a.iter().any(|x| holds_string(x, want)),
        Value::Object(o) => o.values().any(|x| holds_string(x, want)),
        _ => false,
    }
}

/// The arrays in `v` whose entries are objects named `plan` then `build`.
fn unit_lists(v: &Value) -> Vec<Vec<Value>> {
    let mut found = Vec::new();
    let mut stack = vec![v];
    while let Some(v) = stack.pop() {
        match v {
            Value::Array(a) => {
                let names: Vec<&str> = a.iter().map(|u| u["name"].as_str().unwrap_or("")).collect();
                if names == ["plan", "build"] {
                    found.push(a.clone());
                }
                stack.extend(a.iter());
            }
            Value::Object(o) => stack.extend(o.values()),
            _ => {}
        }
    }
    found
}

#[test]
fn a_two_unit_seats_row_says_plan_build_and_copies_the_units_with_their_wall_seconds() {
    let w = two_world("row");
    w.seated();
    assert_eq!(w.bundles().len(), 1, "one bundle: one seat of the line");
    let row = w.row("rig-g", 12);
    assert!(row.get("dropout").is_none_or(Value::is_null), "the seat ran: {row}");
    assert_eq!((row["harness"].as_str(), row["model"].as_str()), (Some("omp"), Some(MODEL_ALIAS)), "as for a one-unit seat: {row}");
    assert!(holds_string(&row, "plan,build"), "the record says units plan,build: {row}");
    let lists = unit_lists(&row);
    assert!(!lists.is_empty(), "the row holds the units list, plan then build: {row}");
    for u in &lists[0] {
        let wall = u.as_object().unwrap().iter().find(|(k, _)| k.contains("wall"));
        assert!(wall.is_some_and(|(_, v)| v.as_f64().is_some_and(|s| s >= 0.0)), "each unit has its wall seconds: {u}");
    }
    // The seat's counters cover both units: one stream, one row.
    assert_eq!(row["tokens_input"], 30, "10 input tokens in the plan unit and 20 in the build unit: {row}");
    assert_eq!(row["tokens_output"], 12, "5 and 7 output tokens: {row}");
}

#[test]
fn a_seat_whose_plan_unit_writes_no_plan_md_is_recorded_as_no_plan_with_no_build_unit() {
    let w = two_world("row-no-plan");
    fs::write(w.fake.join("unit1.sh"), "echo scratch > \"$WS/SCRATCH.txt\"\n").unwrap();
    w.seated();
    assert_eq!(w.bundles().len(), 1, "one bundle");
    assert_eq!(rig_runs(&w.lap).len(), 1, "no build unit ran: {:?}", w.lap.calls());
    let row = w.row("rig-g", 12);
    assert!(holds_string(&row, "no plan"), "the record says no plan: {row}");
    assert!(row["answer"].is_null() || row.get("answer").is_none(), "the seat ends with no answer: {row}");
}

#[test]
fn a_two_unit_rig_whose_model_has_no_plan_table_or_no_wall_seconds_is_not_seated() {
    // The control: with its [plan] table the rig is seated.
    let ok = two_world("plan-control");
    ok.seated();

    let none = World::new("no-plan-table", G_TWO, "[omp]\nthinking = \"off\"\n");
    none.puzzle_issue(5, 12);
    none.run();
    assert!(none.bundles().is_empty() && !none.requests().iter().any(|r| r == "run"), "a rig with no [plan] table is not seated: {:?}", none.requests());
    assert!(none.said().to_lowercase().contains("plan"), "and the controller says why: {}", none.said());

    let no_wall = DEFAULT_MODEL_TOML.replace("wall_seconds = 300\n", "");
    let w = World::new("no-wall", G_TWO, &no_wall);
    w.puzzle_issue(5, 12);
    w.run();
    assert!(w.bundles().is_empty(), "a [plan] table without wall_seconds is not seated");
    assert!(w.said().contains("wall_seconds"), "and the controller names wall_seconds: {}", w.said());
}

#[test]
fn a_two_unit_rig_whose_harness_has_no_plan_or_build_user_prompt_is_not_seated() {
    let ok = two_world("prompts-control");
    ok.seated();
    for (name, missing) in [("no-plan-prompt", "omp-plan.md"), ("no-build-prompt", "omp-build.md")] {
        let w = two_world(name);
        fs::remove_file(w.cwd.join("prompts/user").join(missing)).unwrap();
        w.run();
        assert!(w.bundles().is_empty(), "{name}: a rig whose harness lacks prompts/user/{missing} is not seated");
        assert!(w.said().contains(missing.trim_end_matches(".md")) || w.said().contains(missing), "{name}: the controller names it: {}", w.said());
    }
}
