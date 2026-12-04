//! One part's acceptance suite: a directory of `NN.input` / `NN.expected`
//! pairs and a `bounds.toml`. Suite files are read without following
//! symlinks.

use std::collections::BTreeMap;
use std::fs;
use std::io::{self, Read};
use std::os::unix::fs::MetadataExt;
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

/// Reads a regular file, refusing a symlink. The file is checked with
/// `lstat` before it is opened and compared by device and inode after, so a
/// swap between the two is caught too.
fn read_regular(path: &Path) -> Result<String, Error> {
    let fail = |e: io::Error| Error::io(path, e);
    let not_regular = || {
        let msg = "not a regular file (symlinks are refused)";
        fail(io::Error::new(io::ErrorKind::InvalidInput, msg))
    };
    let before = fs::symlink_metadata(path).map_err(fail)?;
    if !before.file_type().is_file() {
        return Err(not_regular());
    }
    let mut file = fs::File::open(path).map_err(fail)?;
    let after = file.metadata().map_err(fail)?;
    if after.dev() != before.dev() || after.ino() != before.ino() {
        return Err(not_regular());
    }
    let mut text = String::new();
    file.read_to_string(&mut text).map_err(fail)?;
    Ok(text)
}

impl Suite {
    /// Loads one part's directory. An unpaired `.input` or `.expected`, a
    /// missing `bounds.toml`, or any of these files being a symlink, is an
    /// error. Other files are ignored.
    pub fn load(part_dir: &Path) -> Result<Suite, Error> {
        let bounds = Bounds::parse(&read_regular(&part_dir.join("bounds.toml"))?)?;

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
            map.insert(stem.to_string(), read_regular(&path)?);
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
