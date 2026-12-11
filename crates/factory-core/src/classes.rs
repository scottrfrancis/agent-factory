//! The rig classes, `config/classes.toml` (docs/plan.md#rigs-in-configuration, ADR-0022).
//!
//! The classes are a Type Object: one [`Class`] type in code, each instance a class the file
//! names, and a rig an instance that names its class ([`crate::rigs`]). A class is a harness and
//! a model, with the model adapter it is given, `prompts/model/<adapter>.md` and `.toml` (by
//! default the model's name, so two classes can run one model with different setups), and the
//! image it runs in (by default its harness's entry in `[images]`).
//!
//! A rig or graph node may still name a harness and a model in place of a class, which makes an
//! unnamed class ([`Classes::unnamed`]) with the default adapter and image. A checkout with no
//! `config/classes.toml` reads as [`Classes::default`]: the images the controller used before
//! B-88, and no class.

use std::collections::BTreeMap;

use serde::Deserialize;

use crate::error::Error;
use crate::graph::is_part_name;

/// The images of [`Classes::default`]: omp in its own image (B-79), every other harness in the
/// puzzle image.
pub const BUILTIN_IMAGES: [(&str, &str); 4] =
    [("claude-code", "af-puzzle:stage0"), ("pi", "af-puzzle:stage0"), ("codex", "af-puzzle:stage0"), ("omp", "af-puzzle:omp")];

/// One rig class: what a rig of the class runs, with what setup, in which image.
#[derive(Debug, Clone, PartialEq)]
pub struct Class {
    pub harness: String,
    pub model: String,
    /// The model adapter's name, the file stem in `prompts/model/`.
    pub adapter: String,
    pub image: String,
}

/// The file's classes by name, and the image each harness runs in.
#[derive(Debug, Clone, PartialEq)]
pub struct Classes {
    images: BTreeMap<String, String>,
    classes: BTreeMap<String, Class>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct File {
    #[serde(default)]
    images: BTreeMap<String, String>,
    #[serde(default)]
    classes: BTreeMap<String, Entry>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Entry {
    harness: String,
    model: String,
    adapter: Option<String>,
    image: Option<String>,
}

fn bad(why: String) -> Error {
    Error::Classes(why)
}

impl Default for Classes {
    fn default() -> Self {
        let images = BUILTIN_IMAGES.iter().map(|(h, i)| (h.to_string(), i.to_string())).collect();
        Classes { images, classes: BTreeMap::new() }
    }
}

impl Classes {
    /// Reads the file. A harness's image is a non-empty word; a class's name, harness, model and
    /// adapter are [`is_part_name`]s, since they name prompt files; a class needs an image, its
    /// own or its harness's. Unknown keys are errors.
    pub fn parse(text: &str) -> Result<Classes, Error> {
        let file: File = toml::from_str(text).map_err(|e| bad(e.message().to_string()))?;
        if let Some((h, i)) = file.images.iter().find(|(h, i)| !is_part_name(h) || !is_image(i)) {
            return Err(bad(format!("[images] {h} = {i:?} is not a harness and an image")));
        }
        let mut out = Classes { images: file.images, classes: BTreeMap::new() };
        for (name, e) in file.classes {
            let class = out.class_of(&name, e)?;
            out.classes.insert(name, class);
        }
        Ok(out)
    }

    /// The class the file names `name`.
    pub fn get(&self, name: &str) -> Option<&Class> {
        self.classes.get(name)
    }

    /// Every class the file names, by name.
    pub fn iter(&self) -> impl Iterator<Item = (&str, &Class)> {
        self.classes.iter().map(|(n, c)| (n.as_str(), c))
    }

    /// The image `harness` runs in, from `[images]`.
    pub fn image(&self, harness: &str) -> Option<&str> {
        self.images.get(harness).map(String::as_str)
    }

    /// The class a rig or node that names `harness` and `model` in place of a class makes: the
    /// model's own adapter and the harness's image. A harness with no image is an error.
    pub fn unnamed(&self, harness: &str, model: &str) -> Result<Class, Error> {
        let image = self.image(harness).ok_or_else(|| bad(format!("harness {harness:?} has no image in [images]")))?;
        Ok(Class { harness: harness.into(), model: model.into(), adapter: model.into(), image: image.into() })
    }

    fn class_of(&self, name: &str, e: Entry) -> Result<Class, Error> {
        let named = [("name", name), ("harness", e.harness.as_str()), ("model", e.model.as_str()), ("adapter", e.adapter.as_deref().unwrap_or(&e.model))];
        if let Some((field, v)) = named.iter().find(|(_, v)| !is_part_name(v)) {
            return Err(bad(format!("class {name:?}: {field} {v:?} is not a name of lowercase letters, digits, '.', '_' and '-'")));
        }
        let image = match e.image {
            Some(i) if is_image(&i) => i,
            Some(i) => return Err(bad(format!("class {name:?}: image {i:?} is not an image"))),
            None => self.image(&e.harness).ok_or_else(|| bad(format!("class {name:?}: harness {:?} has no image in [images]", e.harness)))?.into(),
        };
        Ok(Class { adapter: e.adapter.unwrap_or_else(|| e.model.clone()), harness: e.harness, model: e.model, image })
    }
}

/// Whether `s` may name an image: a non-empty word with no whitespace.
fn is_image(s: &str) -> bool {
    !s.is_empty() && !s.contains(char::is_whitespace)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_default_runs_omp_in_its_own_image_and_every_other_harness_in_the_puzzle_image() {
        let c = Classes::default();
        assert_eq!(c.image("omp"), Some("af-puzzle:omp"));
        for h in ["claude-code", "pi", "codex"] {
            assert_eq!(c.image(h), Some("af-puzzle:stage0"), "{h}");
        }
        assert_eq!(c.image("emacs"), None);
        assert_eq!(c.iter().count(), 0, "no class");
    }

    #[test]
    fn an_unnamed_class_on_a_harness_with_no_image_is_an_error_naming_it() {
        let e = Classes::parse("[images]\npi = \"x\"\n").unwrap().unnamed("omp", "m").unwrap_err().to_string();
        assert!(e.contains("omp"), "{e}");
    }

    #[test]
    fn a_class_on_a_harness_with_no_image_and_none_of_its_own_is_refused() {
        let e = Classes::parse("[images]\npi = \"x\"\n\n[classes]\nomp-m = { harness = \"omp\", model = \"m\" }\n").unwrap_err().to_string();
        assert!(e.contains("omp-m") && e.contains("image"), "{e}");
        assert!(Classes::parse("[classes]\nomp-m = { harness = \"omp\", model = \"m\", image = \"i\" }\n").is_ok(), "its own image");
    }

    #[test]
    fn names_that_reach_a_prompt_file_and_images_must_be_safe() {
        for class in [
            "\"../x\" = { harness = \"pi\", model = \"m\" }",
            "x = { harness = \"p/i\", model = \"m\" }",
            "x = { harness = \"pi\", model = \"../m\" }",
            "x = { harness = \"pi\", model = \"m\", adapter = \"a/b\" }",
            "x = { harness = \"pi\", model = \"m\", image = \"\" }",
            "x = { harness = \"pi\", model = \"m\", image = \"a b\" }",
        ] {
            assert!(Classes::parse(&format!("[images]\npi = \"i\"\n\n[classes]\n{class}\n")).is_err(), "{class}");
        }
        assert!(Classes::parse("[images]\npi = \"\"\n").is_err());
        assert!(Classes::parse("[images]\nP = \"i\"\n").is_err());
        assert!(Classes::parse("[colours]\n").is_err(), "an unknown table");
    }

    #[test]
    fn the_classes_are_listed_by_name_with_their_own_adapter_and_image() {
        let c = Classes::parse("[images]\npi = \"i\"\n\n[classes]\npi-b = { harness = \"pi\", model = \"m\" }\npi-a = { harness = \"pi\", model = \"m\", adapter = \"lite\", image = \"own\" }\n").unwrap();
        let listed: Vec<(&str, &str, &str)> = c.iter().map(|(n, k)| (n, k.adapter.as_str(), k.image.as_str())).collect();
        assert_eq!(listed, [("pi-a", "lite", "own"), ("pi-b", "m", "i")]);
    }

    #[test]
    fn an_empty_file_has_no_image_and_no_class() {
        let c = Classes::parse("").unwrap();
        assert_eq!((c.image("pi"), c.iter().count()), (None, 0));
    }
}
