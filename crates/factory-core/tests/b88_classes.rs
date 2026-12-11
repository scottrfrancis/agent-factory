//! Acceptance tests for B-88, rig classes (docs/plan.md#rigs-in-configuration, ADR-0022):
//! `config/classes.toml` names the image each harness runs in and each rig class in use.
//!
//! API fixed by these tests, in `factory_core::classes` (a new module):
//!
//! * `Classes::parse(text: &str) -> Result<Classes, factory_core::Error>`: the file's `[images]`
//!   table (harness name to image) and `[classes]` table (class name to an inline table with
//!   `harness`, `model` and optionally `adapter` and `image`). Comments are allowed. A key a class
//!   does not know, and an empty harness or model, are errors.
//! * `Classes::get(&self, name: &str) -> Option<&Class>`.
//! * `Classes::unnamed(&self, harness: &str, model: &str) -> Result<Class, factory_core::Error>`:
//!   the class that a rig or node naming `harness` and `model` inline makes, with the default
//!   adapter and image.
//! * `Class { pub harness: String, pub model: String, pub adapter: String, pub image: String }`,
//!   `Debug + Clone + PartialEq`. `adapter` is the model adapter's name, the file stem in
//!   `prompts/model/`: the class's `adapter` key, else its model. `image` is the class's `image`
//!   key, else its harness's entry in `[images]`.

use factory_core::classes::{Class, Classes};

const FILE: &str = r#"# The image a harness runs in, unless its class names one.
[images]
claude-code = "af-puzzle:stage0"
pi = "af-puzzle:stage0"
codex = "af-puzzle:stage0"
omp = "af-puzzle:omp"

# A rig class: a harness and a model, with a model adapter and an image.
[classes]
pi-coder = { harness = "pi", model = "coder" }
omp-opus = { harness = "omp", model = "claude-opus-5-5" }
codex-glm-lite = { harness = "codex", model = "glm-5.4", adapter = "glm-lite" }
pi-coder-own = { harness = "pi", model = "coder", image = "af-puzzle:own" }
"#;

fn classes() -> Classes {
    Classes::parse(FILE).expect("the file parses")
}

fn class(name: &str) -> Class {
    classes().get(name).unwrap_or_else(|| panic!("no class {name}")).clone()
}

#[test]
fn a_class_names_its_harness_and_its_model() {
    let c = class("pi-coder");
    assert_eq!((c.harness.as_str(), c.model.as_str()), ("pi", "coder"));
}

#[test]
fn a_class_adapter_defaults_to_its_model() {
    assert_eq!(class("pi-coder").adapter, "coder");
    assert_eq!(class("omp-opus").adapter, "claude-opus-5-5");
}

#[test]
fn a_class_may_name_a_model_adapter_other_than_its_models() {
    let c = class("codex-glm-lite");
    assert_eq!((c.model.as_str(), c.adapter.as_str()), ("glm-5.4", "glm-lite"));
}

#[test]
fn a_class_image_defaults_to_its_harnesss_entry_in_images() {
    assert_eq!(class("pi-coder").image, "af-puzzle:stage0");
    assert_eq!(class("omp-opus").image, "af-puzzle:omp");
}

#[test]
fn a_class_may_name_an_image_of_its_own() {
    assert_eq!(class("pi-coder-own").image, "af-puzzle:own");
}

#[test]
fn a_class_that_is_not_in_the_file_is_not_found() {
    assert!(classes().get("pi-ghost").is_none());
    assert!(classes().get("").is_none());
}

#[test]
fn the_inline_form_makes_an_unnamed_class_with_the_default_adapter_and_image() {
    let c = classes().unnamed("omp", "qwen3.6-35b-a3b-mtp").unwrap();
    assert_eq!(
        c,
        Class { harness: "omp".into(), model: "qwen3.6-35b-a3b-mtp".into(), adapter: "qwen3.6-35b-a3b-mtp".into(), image: "af-puzzle:omp".into() }
    );
}

#[test]
fn a_class_with_a_key_the_file_does_not_know_is_refused() {
    let text = FILE.replace("[classes]\n", "[classes]\nbad = { harness = \"pi\", model = \"coder\", colour = \"red\" }\n");
    assert!(Classes::parse(&text).is_err());
}

#[test]
fn a_class_with_an_empty_harness_is_refused() {
    let text = FILE.replace("[classes]\n", "[classes]\nbad = { harness = \"\", model = \"coder\" }\n");
    assert!(Classes::parse(&text).is_err());
}

#[test]
fn a_class_with_an_empty_model_is_refused() {
    let text = FILE.replace("[classes]\n", "[classes]\nbad = { harness = \"pi\", model = \"\" }\n");
    assert!(Classes::parse(&text).is_err());
}

#[test]
fn a_class_without_a_model_is_refused() {
    let text = FILE.replace("[classes]\n", "[classes]\nbad = { harness = \"pi\" }\n");
    assert!(Classes::parse(&text).is_err());
}

#[test]
fn a_file_with_images_and_an_empty_classes_table_has_no_class() {
    let c = Classes::parse("[images]\npi = \"af-puzzle:stage0\"\n\n[classes]\n").expect("parses");
    assert!(c.get("pi-coder").is_none());
    assert_eq!(c.unnamed("pi", "coder").unwrap().image, "af-puzzle:stage0");
}
