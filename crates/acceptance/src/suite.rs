//! One part's acceptance suite: a directory of `NN.input` / `NN.expected`
//! pairs and a `bounds.toml`.

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use crate::{Bounds, Error};

/// One test: the input the binary reads and the output it must print.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Case {
    pub name: String,
    pub input: String,
    pub expected: String,
}

/// A loaded suite, with cases sorted by name.
#[derive(Debug, Clone, PartialEq)]
pub struct Suite {
    pub cases: Vec<Case>,
    pub bounds: Bounds,
}

impl Suite {
    /// Loads one part's directory. An unpaired `.input` or `.expected`, or a
    /// missing `bounds.toml`, is an error. Other files are ignored.
    pub fn load(part_dir: &Path) -> Result<Suite, Error> {
        let bounds_path = part_dir.join("bounds.toml");
        let bounds_text =
            fs::read_to_string(&bounds_path).map_err(|e| Error::io(&bounds_path, e))?;
        let bounds = Bounds::parse(&bounds_text)?;

        let mut inputs = BTreeMap::new();
        let mut expecteds = BTreeMap::new();
        let entries = fs::read_dir(part_dir).map_err(|e| Error::io(part_dir, e))?;
        for entry in entries {
            let entry = entry.map_err(|e| Error::io(part_dir, e))?;
            let path = entry.path();
            let (Some(stem), Some(ext)) = (
                path.file_stem().and_then(|s| s.to_str()),
                path.extension().and_then(|s| s.to_str()),
            ) else {
                continue;
            };
            let map = match ext {
                "input" => &mut inputs,
                "expected" => &mut expecteds,
                _ => continue,
            };
            let text = fs::read_to_string(&path).map_err(|e| Error::io(&path, e))?;
            map.insert(stem.to_string(), text);
        }

        if let Some(name) = expecteds.keys().find(|n| !inputs.contains_key(*n)) {
            return Err(Error::MissingInput(name.clone()));
        }
        let mut cases = Vec::with_capacity(inputs.len());
        for (name, input) in inputs {
            let expected =
                expecteds.remove(&name).ok_or_else(|| Error::MissingExpected(name.clone()))?;
            cases.push(Case { name, input, expected });
        }
        Ok(Suite { cases, bounds })
    }
}
