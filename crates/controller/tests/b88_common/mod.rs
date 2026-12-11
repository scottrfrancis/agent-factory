//! The world of B-88's acceptance tests (docs/plan.md#rigs-in-configuration, ADR-0022): B-78's
//! world (tests/b78_common), with `config/classes.toml` beside `config/rigs.toml`, the model
//! adapters the classes need, and a few helpers for the new configuration. The real `controller`
//! binary runs from `$AF_HOME`, so it never reads the repository's own configuration.
//!
//! Names that stand for a class's effect on a container, all read from what the fake `docker`
//! saw: its harness and model (`who`), its image (a word of its `argv`), its prompt layers
//! (`Seen::channel`, which holds the adapters) and its proxy key (the name `key-<rig>` of the
//! directory it kept).
#![allow(dead_code)]

#[path = "../b78_common/mod.rs"]
pub mod b78;

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;

pub use b78::*;

/// The image each harness runs in.
pub const IMAGES: &str = "[images]
claude-code = \"af-puzzle:stage0\"
pi = \"af-puzzle:stage0\"
codex = \"af-puzzle:stage0\"
omp = \"af-puzzle:omp\"
";

/// The classes the tests use, one to a line.
pub const CLASSES_BODY: &str = "[classes]
pi-coder = { harness = \"pi\", model = \"coder\" }
pi-workhorse = { harness = \"pi\", model = \"workhorse\" }
pi-opus = { harness = \"pi\", model = \"claude-opus-5-5\" }
pi-coder-lite = { harness = \"pi\", model = \"coder\", adapter = \"coder-lite\" }
pi-coder-own = { harness = \"pi\", model = \"coder\", image = \"af-puzzle:own\" }
claude-code-opus = { harness = \"claude-code\", model = \"claude-opus-5-5\" }
claude-code-haiku = { harness = \"claude-code\", model = \"claude-haiku-5-5\" }
claude-code-sonnet = { harness = \"claude-code\", model = \"claude-sonnet-5-5\" }
claude-code-sonnet-own = { harness = \"claude-code\", model = \"claude-sonnet-5-5\", image = \"af-puzzle:expl\" }
claude-code-fable = { harness = \"claude-code\", model = \"claude-fable-5-2\" }
codex-kimi = { harness = \"codex\", model = \"kimi-k3\" }
codex-glm = { harness = \"codex\", model = \"glm-5.4\" }
";

/// `config/classes.toml` with the default images and classes.
pub fn classes_toml() -> String {
    format!("# Rig classes of the test world.\n{IMAGES}\n{CLASSES_BODY}")
}

/// `config/classes.toml` with `pi` running in `pi_image` and the default classes.
pub fn classes_toml_with_pi_image(pi_image: &str) -> String {
    let images = IMAGES.replace("pi = \"af-puzzle:stage0\"", &format!("pi = \"{pi_image}\""));
    format!("{images}\n{CLASSES_BODY}")
}

/// The roles of a world that has no test of its own about them: the validator and the explainer
/// on Claude Code and Sonnet, each with its own key.
pub const ROLES: &str = "validator = { class = \"claude-code-sonnet\", provider = \"anthropic\", key = \"LITELLM_KEY_VALIDATOR\" }
explainer = { class = \"claude-code-sonnet\", provider = \"anthropic\", key = \"LITELLM_KEY_EXPLAINER\" }
";

/// `config/rigs.toml` in standard tables: `[limits]` from `limits`, `[rigs]` from `rigs` and
/// `[roles]` from `roles`, one entry to a line.
pub fn rigs_toml(limits: &str, rigs: &str, roles: &str) -> String {
    format!("# The rigs of the test world.\n[limits]\n{limits}\n\n[rigs]\n{rigs}\n\n[roles]\n{roles}\n")
}

/// The limits the plan gives, which every test that is not about a limit leaves alone.
pub const LIMITS: &str = "wall_seconds = 2700
tokens = 50000000
runs = 3
solution_seconds = 60
solution_memory_mb = 4096
min_left_usd = 0.5
";

/// The model adapters the classes of [`CLASSES_BODY`] need beyond B-78's fixtures.
pub fn write_class_prompts(root: &Path) {
    for m in ["claude-sonnet-5-5", "claude-fable-5-2", "coder-lite"] {
        fs::write(root.join("model").join(format!("{m}.md")), model_adapter(m)).unwrap();
    }
}

/// A world with `rigs_toml` and `classes` as its configuration, and the prompts the classes need.
pub fn world(name: &str, rigs_toml: &str, classes: &str) -> World {
    let w = World::new(name, rigs_toml);
    fs::write(w.af.join("config/classes.toml"), classes).unwrap();
    write_class_prompts(&w.af.join("prompts"));
    w
}

/// A world that reruns day 5 part 1 as issue 12 limited to `rigs`, whose suite comes from issue
/// 9's: no validator, no explainer, and an answer that passes the suite goes to the gate alone.
pub fn rerun_world(name: &str, rigs_toml: &str, classes: &str, rigs: &[&str]) -> World {
    let mut w = world(name, rigs_toml, classes);
    rerun_issue(&mut w, 12, 1, rigs);
    earlier_suite(&w, 1, 9, &GOOD_SUITE);
    w
}

/// A world with a live day 5 part 1, issue 12: the validator and every rig run, and with two
/// rigs that both print 42 the part's explainer starts.
pub fn live_world(name: &str, rigs_toml: &str, classes: &str) -> World {
    let mut w = world(name, rigs_toml, classes);
    live_issue(&mut w, 12, 1);
    w
}

/// Adds `line`, `NAME=value`, to the env file the controller reads.
pub fn add_env(w: &World, line: &str) {
    let path = w.home.join(".config/agent-factory/env");
    let mut text = fs::read_to_string(&path).unwrap_or_default();
    text.push_str(line);
    text.push('\n');
    fs::write(path, text).unwrap();
}

const FAKE_CURL: &str = r##"#!/bin/sh
F=__F__
hdr=$(cat)
key=$(printf '%s' "$hdr" | sed -n 's/^Authorization: Bearer //p' | head -1)
for a in "$@"; do url=$a; done
echo "$url $key" >> $F/curl.log
case "$url" in
  */key/info)
    [ -n "$key" ] && [ -f "$F/keyinfo.$key" ] || exit 7
    printf '%s\n200' "$(cat $F/keyinfo.$key)";;
  *) exit 7;;
esac
"##;

/// A fake `curl` answering the proxy's `/key/info` from `keyinfo.<key>`, as B-41's does.
pub fn fake_curl(w: &World) {
    let path = w.fake.join("bin/curl");
    fs::write(&path, FAKE_CURL.replace("__F__", &w.fake.display().to_string())).unwrap();
    fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
}

/// The proxy's answer for `key`: `spend` of `budget` dollars spent.
pub fn key_info(w: &World, key: &str, spend: f64, budget: f64) {
    fs::write(w.fake.join(format!("keyinfo.{key}")), format!("{{\"info\":{{\"spend\":{spend},\"max_budget\":{budget}}}}}")).unwrap();
}

/// Every line `docker` was called with, the verb first.
pub fn docker_lines(w: &World) -> Vec<String> {
    w.log("docker.log").lines().map(String::from).collect()
}

/// The `docker run` lines that start the explainer's detached container.
pub fn explainer_runs(w: &World) -> Vec<String> {
    docker_lines(w).into_iter().filter(|l| l.starts_with("run ") && l.split_whitespace().any(|t| t == "-d")).collect()
}

/// The names of the detached containers the fake `docker` started, in order.
pub fn explainer_names(w: &World) -> Vec<String> {
    w.log("explainer-names").lines().map(String::from).collect()
}

/// The rows on `records/explainer.jsonl`.
pub fn explainer_rows(w: &World) -> Vec<serde_json::Value> {
    fs::read_to_string(w.af.join("records/explainer.jsonl"))
        .unwrap_or_default()
        .lines()
        .filter(|l| !l.trim().is_empty())
        .map(|l| serde_json::from_str(l).expect("a row is JSON"))
        .collect()
}

/// The newest row of the role `role` on `records/puzzle.jsonl`.
pub fn role_row(w: &World, role: &str) -> serde_json::Value {
    puzzle_rows(w)
        .into_iter()
        .rev()
        .find(|r| r["role"] == role)
        .unwrap_or_else(|| panic!("no {role} row: {:?}\n{}", puzzle_rows(w), w.controller_log()))
}

/// Everything the controller said: its standard output and error, and its log.
pub fn said(w: &World, out: &std::process::Output) -> String {
    format!("{}{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr), w.controller_log())
}

/// An ISO time of the Docker daemon's kind, `seconds` ago.
pub fn docker_time_ago(seconds: u64) -> String {
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs().saturating_sub(seconds);
    let (days, rem) = (now / 86_400, now % 86_400);
    // Days since 1970-01-01 to a civil date (Howard Hinnant's algorithm).
    let z = days as i64 + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!("{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}.000000000Z", rem / 3600, rem % 3600 / 60, rem % 60)
}
