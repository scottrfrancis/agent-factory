//! The factory's equipment as the controller runs it (docs/plan.md#rigs-in-configuration,
//! ADR-0022): each rig and role with its rig class, read from `config/rigs.toml` and
//! `config/classes.toml`, and the check `controller check-config` runs on them.
//!
//! The classes are a Type Object (`factory_core::classes`): a class is the type, and a rig,
//! a graph node or a role an instance that names it. [`rig`] and [`role`] give one its class
//! ([`Equipped`]), by name or unnamed; its proxy key and limits are `RigConfig::key` and
//! `RigConfig::limits`. A role that `[roles]` leaves out is the controller's own, as it was before
//! B-88: the validator on Claude Code and Sonnet 5.5, the explainer on Claude Code and Fable 5.2.
//! The explainer's runner builds a Claude Code command line, so [`explainer`] refuses a class on
//! any other harness until B-90.
//!
//! The limits and images are configuration, so the variables that set them before B-88 are
//! retired ([`RETIRED`]): a pass started with one of them set stops ([`retired`]).

use std::fs;
use std::path::{Path, PathBuf};

use factory_core::classes::{Class, Classes};
use factory_core::graph::Node;
use factory_core::{Rig, RigConfig};

use crate::graph_run::{self, LineGraph};
use crate::prompts::SYSTEM_PROMPT_WORDS;
use crate::{explainer, runner};

/// The validator's role.
pub const VALIDATOR: &str = "validator";
/// The explainer's role.
pub const EXPLAINER: &str = "explainer";

/// The harness and provider of a role `[roles]` leaves out.
const BUILTIN_HARNESS: &str = "claude-code";
const BUILTIN_PROVIDER: &str = "anthropic";

/// The variables B-88 retired: each limit is in `config/rigs.toml`, each image in
/// `config/classes.toml`.
pub const RETIRED: [&str; 6] =
    ["AF_PART_SECONDS", "AF_EXPLAINER_SECONDS", "AF_SOLVER_TOKENS", "AF_VALIDATOR_TOKENS", "AF_SOLUTION_SECONDS", "AF_PUZZLE_IMAGE"];

/// Why a pass may not start, naming each retired variable `is_set` finds; `None` when none is.
pub fn retired(is_set: impl Fn(&str) -> bool) -> Option<String> {
    let set: Vec<&str> = RETIRED.into_iter().filter(|v| is_set(v)).collect();
    (!set.is_empty()).then(|| {
        format!("{} set, which B-88 retired: each limit is in config/rigs.toml and each image in config/classes.toml", set.join(", "))
    })
}

/// A rig or a role with its class: the rig a seat runs, the class's name (`""` for an unnamed
/// class) and the class, whose adapter and image the seat takes.
#[derive(Debug, Clone, PartialEq)]
pub struct Equipped {
    pub rig: Rig,
    pub class_name: String,
    pub class: Class,
}

impl Equipped {
    fn of(name: &str, provider: &str, class_name: &str, class: Class) -> Equipped {
        let rig = Rig { name: name.into(), harness: class.harness.clone(), model: class.model.clone(), provider: provider.into(), effort: None };
        Equipped { rig, class_name: class_name.into(), class }
    }
}

/// The one-session rig `name` with its class: the class it names, or the unnamed class of its
/// harness and model.
pub fn rig(rigs: &RigConfig, classes: &Classes, name: &str) -> Result<Equipped, String> {
    let r = rigs.rigs.iter().find(|r| r.name == name).ok_or_else(|| format!("config/rigs.toml names no rig {name}"))?;
    let class_name = rigs.class(name).unwrap_or_default();
    let class = match class_name {
        "" => classes.unnamed(&r.harness, &r.model).map_err(|e| format!("{name}: {e}"))?,
        c => classes.get(c).cloned().ok_or_else(|| format!("{name} names class {c}, which config/classes.toml does not hold"))?,
    };
    Ok(Equipped::of(name, &r.provider, class_name, class))
}

/// A graph line `rig` as its seat's row records it: the node `n` it is recorded as, resolved
/// against the classes, on the line's rig.
pub fn recorded_node(rig: &str, n: &Node) -> Equipped {
    let class = Class { harness: n.harness.clone(), model: n.model.clone(), adapter: n.adapter.clone(), image: n.image.clone() };
    Equipped::of(rig, &n.provider, &n.class, class)
}

/// The role `name` with its class: `[roles]`'s, or the controller's own when it names none.
pub fn role(rigs: &RigConfig, classes: &Classes, name: &str) -> Result<Equipped, String> {
    match rigs.role(name) {
        Some(r) => {
            let class = classes
                .get(&r.class)
                .cloned()
                .ok_or_else(|| format!("{name} names class {}, which config/classes.toml does not hold", r.class))?;
            Ok(Equipped::of(name, &r.provider, &r.class, class))
        }
        None => {
            let model = builtin_model(name).ok_or_else(|| format!("{name} is no role"))?;
            let class = classes.unnamed(BUILTIN_HARNESS, model).map_err(|e| format!("{name}: {e}"))?;
            Ok(Equipped::of(name, BUILTIN_PROVIDER, "", class))
        }
    }
}

/// The model of a role `[roles]` leaves out, the one it ran on before B-88.
fn builtin_model(role: &str) -> Option<&'static str> {
    match role {
        VALIDATOR => Some("claude-sonnet-5-5"),
        EXPLAINER => Some("claude-fable-5-2"),
        _ => None,
    }
}

/// The explainer's role, refused with a class on a harness other than [`explainer::HARNESS`].
pub fn explainer(rigs: &RigConfig, classes: &Classes) -> Result<Equipped, String> {
    let e = role(rigs, classes, EXPLAINER)?;
    if e.class.harness != explainer::HARNESS {
        return Err(format!(
            "{EXPLAINER}'s class {} runs {}, and the {EXPLAINER}'s runner starts {} only",
            e.class_name,
            e.class.harness,
            explainer::HARNESS
        ));
    }
    Ok(e)
}

/// `config/classes.toml` from the first of `dirs` that holds it, or the built-in images and no
/// class when none does.
pub fn load_classes(dirs: &[PathBuf]) -> Result<Classes, String> {
    match dirs.iter().map(|d| d.join("classes.toml")).find(|p| p.is_file()) {
        Some(p) => read_classes(&p),
        None => Ok(Classes::default()),
    }
}

fn read_classes(path: &Path) -> Result<Classes, String> {
    let text = fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    Classes::parse(&text).map_err(|e| format!("{}: {e}", path.display()))
}

/// `controller check-config` in `dir`: `config/classes.toml`, which it needs, `config/rigs.toml`
/// and every graph, against `dir/prompts/`. One line for each class, rig, role and graph line,
/// `Ok` when it passes and an error saying why when not; an error when a file cannot be read.
pub fn check(dir: &Path) -> Result<Vec<Result<String, String>>, String> {
    let classes = read_classes(&dir.join("config/classes.toml"))?;
    let rigs = graph_run::read_rigs(dir)?;
    let mut out: Vec<Result<String, String>> = classes.iter().map(|(n, c)| check_class(dir, n, c)).collect();
    for r in rigs.rigs.iter().filter(|r| rigs.graph(&r.name).is_none()) {
        out.push(check_rig(&rigs, &classes, &r.name));
    }
    out.push(role(&rigs, &classes, VALIDATOR).map(|v| said(VALIDATOR, &v)));
    out.push(explainer(&rigs, &classes).map(|e| said(EXPLAINER, &e)));
    for (rig, line) in graph_run::load_lines(dir, &rigs, &classes) {
        out.push(line.and_then(|l| named_nodes(&rig, &l)).map_err(|e| format!("{rig}: {e}")));
    }
    Ok(out)
}

fn said(name: &str, e: &Equipped) -> String {
    format!("{name}: class {:?}, {} on {}", e.class_name, e.class.harness, e.class.model)
}

/// A class's harness is one the runner starts, its harness and model adapters are files, and its
/// model adapter's settings, `prompts/model/<adapter>.toml` when there is one, set an `[omp]`
/// `lsp` that is a boolean or none (B-101) and an `[omp]` `system_prompt` that is one of
/// [`SYSTEM_PROMPT_WORDS`] or none (B-100).
fn check_class(dir: &Path, name: &str, c: &Class) -> Result<String, String> {
    if !runner::HARNESSES.contains(&c.harness.as_str()) {
        return Err(format!("class {name} runs harness {}, which the runner does not start", c.harness));
    }
    for rel in [format!("harness/{}.md", c.harness), format!("model/{}.md", c.adapter)] {
        if !dir.join("prompts").join(&rel).is_file() {
            return Err(format!("class {name} needs prompts/{rel}, which is missing"));
        }
    }
    let rel = format!("model/{}.toml", c.adapter);
    let settings = fs::read_to_string(dir.join("prompts").join(&rel)).ok().and_then(|t| t.parse::<toml::Table>().ok());
    let omp = settings.as_ref().and_then(|t| t.get("omp")).and_then(toml::Value::as_table);
    if let Some(v) = omp.and_then(|o| o.get("lsp")).filter(|v| !v.is_bool()) {
        return Err(format!("class {name}: prompts/{rel} sets [omp] lsp = {v}, which is not true or false"));
    }
    let word = |v: &toml::Value| v.as_str().is_some_and(|s| SYSTEM_PROMPT_WORDS.contains(&s));
    if let Some(v) = omp.and_then(|o| o.get("system_prompt")).filter(|v| !word(v)) {
        return Err(format!("class {name}: prompts/{rel} sets [omp] system_prompt = {v}, which is not one of {SYSTEM_PROMPT_WORDS:?}"));
    }
    Ok(format!("class {name}: passes"))
}

/// A one-session rig names a class the file holds, not a harness and a model.
fn check_rig(rigs: &RigConfig, classes: &Classes, name: &str) -> Result<String, String> {
    if rigs.class(name).is_none() {
        return Err(format!("{name} names a harness and a model in place of a class"));
    }
    rig(rigs, classes, name).map(|e| said(name, &e))
}

/// Every node of a line's graph names a class.
fn named_nodes(rig: &str, line: &LineGraph) -> Result<String, String> {
    match line.graph.nodes.iter().find(|n| n.class.is_empty()) {
        Some(n) => Err(format!("node {} names a harness and a model in place of a class", n.id)),
        None => Ok(format!("{rig}: config/graphs/{}.toml passes", line.name)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const CLASSES: &str = "[images]\nclaude-code = \"cc\"\npi = \"pi-img\"\n\n[classes]\npi-coder = { harness = \"pi\", model = \"coder\", adapter = \"lite\" }\ncc-sonnet = { harness = \"claude-code\", model = \"claude-sonnet-5-5\", image = \"own\" }\n";

    fn classes() -> Classes {
        Classes::parse(CLASSES).unwrap()
    }

    fn rigs(text: &str) -> RigConfig {
        let mut r = RigConfig::parse(text).unwrap();
        r.resolve(&classes());
        r
    }

    const RIGS: &str = "[rigs]\nrig-a = { class = \"pi-coder\", provider = \"litellm\" }\nrig-b = { harness = \"pi\", model = \"m\", provider = \"p\" }\nrig-c = { class = \"pi-ghost\", provider = \"litellm\" }\n";

    #[test]
    fn a_rig_naming_a_class_runs_the_class_with_its_own_provider() {
        let e = rig(&rigs(RIGS), &classes(), "rig-a").unwrap();
        assert_eq!(e.class_name, "pi-coder");
        assert_eq!(e.rig, Rig { name: "rig-a".into(), harness: "pi".into(), model: "coder".into(), provider: "litellm".into(), effort: None });
        assert_eq!((e.class.adapter.as_str(), e.class.image.as_str()), ("lite", "pi-img"));
    }

    #[test]
    fn an_inline_rig_runs_its_unnamed_class() {
        let e = rig(&rigs(RIGS), &classes(), "rig-b").unwrap();
        assert_eq!(e.class_name, "");
        assert_eq!((e.rig.harness.as_str(), e.rig.model.as_str(), e.rig.provider.as_str()), ("pi", "m", "p"));
        assert_eq!((e.class.adapter.as_str(), e.class.image.as_str()), ("m", "pi-img"));
    }

    #[test]
    fn a_rig_that_is_not_there_or_names_a_missing_class_is_an_error_naming_it() {
        assert!(rig(&rigs(RIGS), &classes(), "rig-c").unwrap_err().contains("pi-ghost"));
        assert!(rig(&rigs(RIGS), &classes(), "rig-z").unwrap_err().contains("rig-z"));
        let no_image = rig(&rigs("[rigs]\nrig-a = { harness = \"omp\", model = \"m\", provider = \"p\" }\n"), &classes(), "rig-a");
        assert!(no_image.unwrap_err().contains("rig-a"));
    }

    #[test]
    fn a_role_the_file_leaves_out_is_the_controllers_own_on_claude_code() {
        let r = rigs(RIGS);
        let v = role(&r, &Classes::default(), VALIDATOR).unwrap();
        assert_eq!((v.class_name.as_str(), v.rig.harness.as_str(), v.rig.model.as_str(), v.rig.provider.as_str()), ("", "claude-code", "claude-sonnet-5-5", "anthropic"));
        assert_eq!(v.class.image, "af-puzzle:stage0");
        let e = role(&r, &Classes::default(), EXPLAINER).unwrap();
        assert_eq!((e.rig.name.as_str(), e.rig.model.as_str()), ("explainer", "claude-fable-5-2"));
        assert!(role(&r, &Classes::default(), "reviewer").unwrap_err().contains("reviewer"));
        assert!(role(&r, &Classes::parse("").unwrap(), VALIDATOR).is_err(), "no image for Claude Code");
    }

    const ROLES: &str = "\n[roles]\nvalidator = { class = \"pi-coder\", provider = \"litellm\", key = \"K\" }\nexplainer = { class = \"cc-sonnet\", provider = \"anthropic\", key = \"E\" }\n";

    #[test]
    fn a_role_runs_its_class_with_its_own_provider() {
        let r = rigs(&format!("{RIGS}{ROLES}"));
        let v = role(&r, &classes(), VALIDATOR).unwrap();
        assert_eq!((v.class_name.as_str(), v.rig.name.as_str(), v.rig.harness.as_str(), v.rig.provider.as_str()), ("pi-coder", "validator", "pi", "litellm"));
        let e = explainer(&r, &classes()).unwrap();
        assert_eq!((e.class_name.as_str(), e.rig.model.as_str(), e.class.image.as_str()), ("cc-sonnet", "claude-sonnet-5-5", "own"));
        let ghost = rigs(&format!("{RIGS}{}", ROLES.replace("cc-sonnet", "cc-ghost")));
        assert!(explainer(&ghost, &classes()).unwrap_err().contains("cc-ghost"));
    }

    #[test]
    fn the_explainer_is_refused_on_a_harness_other_than_claude_code() {
        let r = rigs(&format!("{RIGS}{}", ROLES.replace("cc-sonnet", "pi-coder")));
        let e = explainer(&r, &classes()).unwrap_err();
        assert!(e.contains("explainer") && e.contains("pi-coder") && e.contains(" pi,"), "{e}");
        assert!(role(&r, &classes(), EXPLAINER).is_ok(), "the role itself is a rig");
    }

    #[test]
    fn a_graph_line_is_its_recorded_nodes_class_on_the_lines_rig() {
        let n = Node {
            id: "B2".into(),
            op: "build".into(),
            class: "pi-coder".into(),
            harness: "pi".into(),
            model: "coder".into(),
            provider: "litellm".into(),
            adapter: "lite".into(),
            image: "img".into(),
        };
        let e = recorded_node("rig-b", &n);
        assert_eq!(e.rig, Rig { name: "rig-b".into(), harness: "pi".into(), model: "coder".into(), provider: "litellm".into(), effort: None });
        assert_eq!(e.class_name, "pi-coder");
        assert_eq!(e.class, Class { harness: "pi".into(), model: "coder".into(), adapter: "lite".into(), image: "img".into() });
    }

    #[test]
    fn a_retired_variable_is_named_and_none_set_is_none() {
        assert_eq!(retired(|_| false), None);
        let said = retired(|v| v == "AF_PUZZLE_IMAGE" || v == "AF_PART_SECONDS").unwrap();
        assert!(said.starts_with("AF_PART_SECONDS, AF_PUZZLE_IMAGE set, which B-88 retired"), "{said}");
        for v in RETIRED {
            assert!(retired(|k| k == v).unwrap().contains(v), "{v}");
        }
    }

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("equipment-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn classes_come_from_the_first_directory_that_holds_them_else_the_built_in_images() {
        let (a, b) = (tmp("first"), tmp("second"));
        assert_eq!(load_classes(&[a.clone(), b.clone()]).unwrap(), Classes::default());
        fs::write(b.join("classes.toml"), CLASSES).unwrap();
        assert_eq!(load_classes(&[a.clone(), b.clone()]).unwrap(), classes());
        fs::write(a.join("classes.toml"), "[images]\npi = \"x\"\n").unwrap();
        assert_eq!(load_classes(&[a.clone(), b]).unwrap().image("pi"), Some("x"));
        fs::write(a.join("classes.toml"), "[images]\npi = 3\n").unwrap();
        assert!(load_classes(&[a.clone()]).unwrap_err().contains("classes.toml"));
    }

    #[test]
    fn a_class_needs_a_harness_the_runner_starts_and_both_its_adapters() {
        let d = tmp("class");
        let c = |h: &str| Class { harness: h.into(), model: "m".into(), adapter: "a".into(), image: "i".into() };
        assert!(check_class(&d, "x", &c("emacs")).unwrap_err().contains("emacs"));
        assert!(check_class(&d, "x", &c("pi")).unwrap_err().contains("prompts/harness/pi.md"));
        fs::create_dir_all(d.join("prompts/harness")).unwrap();
        fs::write(d.join("prompts/harness/pi.md"), "").unwrap();
        assert!(check_class(&d, "x", &c("pi")).unwrap_err().contains("prompts/model/a.md"));
        fs::create_dir_all(d.join("prompts/model")).unwrap();
        fs::write(d.join("prompts/model/a.md"), "").unwrap();
        assert!(check_class(&d, "x", &c("pi")).is_ok());
    }

    #[test]
    fn the_check_refuses_an_unnamed_class_and_a_missing_one() {
        let r = rigs(RIGS);
        assert_eq!(check_rig(&r, &classes(), "rig-a").unwrap(), "rig-a: class \"pi-coder\", pi on coder");
        assert!(check_rig(&r, &classes(), "rig-b").unwrap_err().contains("rig-b"));
        assert!(check_rig(&r, &classes(), "rig-c").unwrap_err().contains("pi-ghost"));
    }
}
