//! The data-diode filter: only `src/` trees and the public scoreboard pass,
//! and nothing passes if any accepted answer appears in it. A rig's crate is
//! often a Cargo workspace, so every `src/` below the crate passes at its
//! path, such as `common/src/` and `day04/src/`. The filter never enters a
//! directory named `vendor`, `target` or `tests`, at any depth.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use crate::{Error, check_day};

/// One passing rig crate: a full crate directory from the private data repo,
/// a single crate or a Cargo workspace.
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

/// Copies every `src/` directory under each solution's crate to
/// `out/2026/day-NN/<rig>/<path below the crate>` and writes `scoreboard` to
/// `out/2026/day-NN/scoreboard.md`, nothing else. Symlinks are skipped,
/// never followed, and [`SKIPPED_DIRS`] are never entered. A crate with no
/// file under a `src/` is refused. Every file is read and checked before any
/// is written, so a leak leaves nothing under `out`. Returns the published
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

        let meta = fs::symlink_metadata(&s.crate_dir)
            .map_err(|e| Error::Solution(format!("{}: {e}", s.crate_dir.display())))?;
        if !meta.is_dir() {
            return Err(Error::Solution(format!("{} is not a directory", s.crate_dir.display())));
        }
        let mut found = Vec::new();
        walk(&s.crate_dir, "", false, &mut found)?;
        if found.is_empty() {
            return Err(Error::Solution(format!("{} has no file under a src/", s.crate_dir.display())));
        }
        for (rel, path) in found {
            let bytes = fs::read(&path).map_err(|e| Error::Io(format!("reading {}: {e}", path.display())))?;
            let published = format!("{day_dir}/{}/{rel}", s.rig);
            check_text(&format!("the path {published}"), &format!("{}/{rel}", s.rig), answers)?;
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

/// Directories the filter never enters: vendored crates, build output and
/// tests, which may hold the puzzle's examples.
pub const SKIPPED_DIRS: &[&str] = &["vendor", "target", "tests"];

/// Collects the regular files under `dir` that lie under a directory named
/// `src` (`in_src` says `dir` already does), without following symlinks or
/// entering [`SKIPPED_DIRS`]. Paths are relative to the walk's root.
fn walk(dir: &Path, prefix: &str, in_src: bool, found: &mut Vec<(String, PathBuf)>) -> Result<(), Error> {
    let entries = fs::read_dir(dir).map_err(|e| Error::Io(format!("listing {}: {e}", dir.display())))?;
    for entry in entries {
        let entry = entry.map_err(|e| Error::Io(format!("listing {}: {e}", dir.display())))?;
        let path = entry.path();
        let name = entry
            .file_name()
            .into_string()
            .map_err(|_| Error::Solution(format!("{} has a name that is not UTF-8", path.display())))?;
        let rel = if prefix.is_empty() { name.clone() } else { format!("{prefix}/{name}") };
        // `file_type` does not follow symlinks, so a link is neither a file
        // nor a directory here and is skipped.
        let kind = entry.file_type().map_err(|e| Error::Io(format!("{}: {e}", path.display())))?;
        if kind.is_dir() {
            if !SKIPPED_DIRS.contains(&name.as_str()) {
                walk(&path, &rel, in_src || name == "src", found)?;
            }
        } else if kind.is_file() && in_src {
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

    fn tmp(name: &str) -> PathBuf {
        let p = std::env::temp_dir().join(format!("b60-filter-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&p);
        fs::create_dir_all(&p).unwrap();
        p
    }

    fn put(root: &Path, rel: &str) {
        let p = root.join(rel);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, format!("// {rel}\n")).unwrap();
    }

    /// Every file under `root`, relative, sorted.
    fn staged(root: &Path) -> Vec<String> {
        fn list(root: &Path, dir: &Path, v: &mut Vec<String>) {
            let Ok(rd) = fs::read_dir(dir) else { return };
            for e in rd {
                let p = e.unwrap().path();
                if p.is_dir() {
                    list(root, &p, v);
                } else {
                    v.push(p.strip_prefix(root).unwrap().to_string_lossy().into_owned());
                }
            }
        }
        let mut v = Vec::new();
        list(root, root, &mut v);
        v.sort();
        v
    }

    #[test]
    fn every_src_of_a_workspace_is_copied_at_its_path_and_vendor_target_and_tests_are_never_entered() {
        let c = tmp("ws-crate");
        for rel in [
            "Cargo.toml",
            "common/Cargo.toml",
            "common/src/lib.rs",
            "common/src/deep/er/mod.rs",
            "day04/src/main.rs",
            "day04/src/vendor/x.rs",
            "day04/src/tests/example.rs",
            "day04/src/target/y.rs",
            "day04/tests/t.rs",
            "tests/src/t.rs",
            "vendor/somecrate/src/lib.rs",
            "target/debug/build/x/src/gen.rs",
            "day04/vendor/inner/src/lib.rs",
            "PLAN.md",
        ] {
            put(&c, rel);
        }
        let out = tmp("ws-out");
        let paths = stage(4, &[Solution { rig: "rig-a".into(), crate_dir: c }], "board\n", &[], &out).unwrap();
        let want = [
            "2026/day-04/rig-a/common/src/deep/er/mod.rs",
            "2026/day-04/rig-a/common/src/lib.rs",
            "2026/day-04/rig-a/day04/src/main.rs",
            "2026/day-04/scoreboard.md",
        ];
        assert_eq!(staged(&out), want);
        let listed: Vec<String> = paths.iter().map(|p| p.to_string_lossy().into_owned()).collect();
        assert_eq!(listed, want);
    }

    #[test]
    fn a_crate_with_no_src_is_refused() {
        let c = tmp("nosrc-crate");
        put(&c, "Cargo.toml");
        put(&c, "vendor/x/src/lib.rs");
        let out = tmp("nosrc-out");
        let err = stage(4, &[Solution { rig: "rig-a".into(), crate_dir: c }], "board\n", &[], &out).unwrap_err();
        assert!(matches!(err, Error::Solution(_)), "{err:?}");
        assert!(staged(&out).is_empty());
    }

    #[test]
    fn a_missing_crate_is_refused() {
        let out = tmp("missing-out");
        let gone = out.join("no-such-crate");
        let err = stage(4, &[Solution { rig: "rig-a".into(), crate_dir: gone }], "board\n", &[], &out).unwrap_err();
        assert!(matches!(err, Error::Solution(_)), "{err:?}");
    }

    #[test]
    fn an_answer_in_a_member_crates_src_is_a_leak() {
        let c = tmp("leak-crate");
        put(&c, "day04/src/main.rs");
        fs::write(c.join("day04/src/main.rs"), "const A: &str = \"4001111\";\n").unwrap();
        let out = tmp("leak-out");
        let err = stage(4, &[Solution { rig: "rig-a".into(), crate_dir: c }], "board\n", &["4001111".into()], &out)
            .unwrap_err();
        assert!(matches!(err, Error::Leak(_)), "{err:?}");
        assert!(staged(&out).is_empty());
    }

    #[test]
    fn an_answer_in_a_published_path_is_a_leak() {
        let c = tmp("path-crate");
        put(&c, "day4001111/src/main.rs");
        let out = tmp("path-out");
        let err = stage(4, &[Solution { rig: "rig-a".into(), crate_dir: c }], "board\n", &["4001111".into()], &out)
            .unwrap_err();
        assert!(matches!(err, Error::Leak(_)), "{err:?}");
    }
}
