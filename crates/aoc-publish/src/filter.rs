//! The data-diode filter: only `src/` trees and the public scoreboard pass,
//! and nothing passes if any accepted answer appears in it.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use crate::{Error, check_day};

/// One passing rig crate: a full crate directory from the private data repo.
#[derive(Debug, Clone)]
pub struct Solution {
    pub rig: String,
    pub crate_dir: PathBuf,
}

/// Fails with [`Error::Leak`] when any non-empty answer is a substring of
/// `bytes`. The message names `what`, never the answer.
pub(crate) fn check_bytes(what: &str, bytes: &[u8], answers: &[String]) -> Result<(), Error> {
    for a in answers.iter().filter(|a| !a.is_empty()) {
        let needle = a.as_bytes();
        if bytes.windows(needle.len()).any(|w| w == needle) {
            return Err(Error::Leak(format!("an accepted answer appears in {what}")));
        }
    }
    Ok(())
}

pub(crate) fn check_text(what: &str, text: &str, answers: &[String]) -> Result<(), Error> {
    check_bytes(what, text.as_bytes(), answers)
}

/// Copies each solution's `src/` to `out/2026/day-NN/<rig>/src/` and writes
/// `scoreboard` to `out/2026/day-NN/scoreboard.md`, nothing else. Symlinks
/// are skipped, never followed. Every file is read and checked before any is
/// written, so a leak leaves nothing under `out`. Returns the published
/// paths, relative to `out`, sorted.
pub fn stage(
    day: u8,
    solutions: &[Solution],
    scoreboard: &str,
    answers: &[String],
    out: &Path,
) -> Result<Vec<PathBuf>, Error> {
    check_day(day)?;
    let day_dir = format!("2026/day-{day:02}");

    // Relative path (with `/`) to contents, all gathered before writing.
    let mut files: BTreeMap<String, Vec<u8>> = BTreeMap::new();
    check_text("the scoreboard", scoreboard, answers)?;
    files.insert(format!("{day_dir}/scoreboard.md"), scoreboard.as_bytes().to_vec());

    let mut seen = Vec::new();
    for s in solutions {
        if !factory_core::thread::is_rig_name(&s.rig) {
            return Err(Error::InvalidRig(s.rig.clone()));
        }
        if seen.contains(&s.rig.as_str()) {
            return Err(Error::Solution(format!("rig {} is listed twice", s.rig)));
        }
        seen.push(s.rig.as_str());

        let src = s.crate_dir.join("src");
        let meta = fs::symlink_metadata(&src)
            .map_err(|e| Error::Solution(format!("{}: {e}", src.display())))?;
        if !meta.is_dir() {
            return Err(Error::Solution(format!("{} is not a directory", src.display())));
        }
        let mut found = Vec::new();
        walk(&src, "", &mut found)?;
        for (rel, path) in found {
            let bytes = fs::read(&path).map_err(|e| Error::Io(format!("reading {}: {e}", path.display())))?;
            let published = format!("{day_dir}/{}/src/{rel}", s.rig);
            check_text(&format!("the path {published}"), &format!("{}/src/{rel}", s.rig), answers)?;
            check_bytes(&published, &bytes, answers)?;
            files.insert(published, bytes);
        }
    }

    if let Err(e) = write_all(out, &files) {
        let _ = fs::remove_dir_all(out.join(&day_dir));
        return Err(e);
    }
    Ok(files.keys().map(PathBuf::from).collect())
}

/// Collects the regular files under `dir`, without following symlinks.
fn walk(dir: &Path, prefix: &str, found: &mut Vec<(String, PathBuf)>) -> Result<(), Error> {
    let entries = fs::read_dir(dir).map_err(|e| Error::Io(format!("listing {}: {e}", dir.display())))?;
    for entry in entries {
        let entry = entry.map_err(|e| Error::Io(format!("listing {}: {e}", dir.display())))?;
        let path = entry.path();
        let name = entry
            .file_name()
            .into_string()
            .map_err(|_| Error::Solution(format!("{} has a name that is not UTF-8", path.display())))?;
        let rel = if prefix.is_empty() { name } else { format!("{prefix}/{name}") };
        // `file_type` does not follow symlinks, so a link is neither a file
        // nor a directory here and is skipped.
        let kind = entry.file_type().map_err(|e| Error::Io(format!("{}: {e}", path.display())))?;
        if kind.is_dir() {
            walk(&path, &rel, found)?;
        } else if kind.is_file() {
            found.push((rel, path));
        }
    }
    Ok(())
}

fn write_all(out: &Path, files: &BTreeMap<String, Vec<u8>>) -> Result<(), Error> {
    for (rel, bytes) in files {
        let path = out.join(rel);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(|e| Error::Io(format!("creating {}: {e}", parent.display())))?;
        }
        fs::write(&path, bytes).map_err(|e| Error::Io(format!("writing {}: {e}", path.display())))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_answers_never_match() {
        assert!(check_text("x", "abc", &[String::new()]).is_ok());
        assert!(check_text("x", "", &["1".into()]).is_ok());
    }

    #[test]
    fn a_leak_message_does_not_carry_the_answer() {
        let Err(Error::Leak(msg)) = check_text("the scoreboard", "a 123456 b", &["123456".into()]) else {
            panic!("no leak");
        };
        assert!(!msg.contains("123456"));
    }

    #[test]
    fn an_invalid_day_is_refused() {
        let out = std::env::temp_dir().join(format!("b09-unit-{}", std::process::id()));
        assert!(matches!(stage(0, &[], "", &[], &out), Err(Error::InvalidDay(0))));
        assert!(matches!(stage(26, &[], "", &[], &out), Err(Error::InvalidDay(26))));
    }
}
