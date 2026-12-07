//! The data-diode filter: only `src/` trees and the public scoreboard pass,
//! and nothing passes if what would pass holds anything on the [`Blacklist`].
//! A rig's crate is often a Cargo workspace, so every `src/` below the crate
//! passes at its path, such as `common/src/` and `day04/src/`. The filter
//! never enters a directory named `vendor`, `target` or `tests`, at any depth.
//! Each `.rs` file passes without its `#[cfg(test)]` items, and a file that
//! only `#[cfg(test)]` declarations reach does not pass (B-62).
//!
//! [`stage_with`] refuses the whole publication when any file fails the
//! black list. B-67's [`crate::Publication`] reads each line's code with
//! [`code_files`] and asks [`failed_check`] which check it fails, so it can
//! withhold that line alone.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

use crate::strip::{ModDecl, strip};
use crate::blacklist::Check;
use crate::{Blacklist, Error, check_day};

/// One passing rig crate: a full crate directory from the private data repo,
/// a single crate or a Cargo workspace.
#[derive(Debug, Clone)]
pub struct Solution {
    pub rig: String,
    pub crate_dir: PathBuf,
}

/// True when any non-empty answer is a substring of `bytes`.
pub(crate) fn contains_answer(bytes: &[u8], answers: &[String]) -> bool {
    answers.iter().filter(|a| !a.is_empty()).any(|a| bytes.windows(a.len()).any(|w| w == a.as_bytes()))
}

/// Fails with [`Error::Leak`] when any non-empty answer is a substring of
/// `text`. The message names `what`, never the answer.
pub(crate) fn check_text(what: &str, text: &str, answers: &[String]) -> Result<(), Error> {
    if contains_answer(text.as_bytes(), answers) {
        return Err(Error::Leak(format!("an accepted answer appears in {what}")));
    }
    Ok(())
}

/// [`stage_with`] against only the accepted answers.
pub fn stage(
    day: u8,
    solutions: &[Solution],
    scoreboard: &str,
    answers: &[String],
    out: &Path,
) -> Result<Vec<PathBuf>, Error> {
    stage_with(day, solutions, scoreboard, &Blacklist::answers(answers), out)
}

/// Copies every `src/` directory under each solution's crate to
/// `out/2026/day-NN/<rig>/<path below the crate>` and writes `scoreboard` to
/// `out/2026/day-NN/scoreboard.md`, nothing else. Symlinks are skipped,
/// never followed, and [`SKIPPED_DIRS`] are never entered. Each `.rs` file is
/// copied without its `#[cfg(test)]` items, and a file only they declare is
/// left out. A crate with no file under a `src/`, a `.rs` file that is not
/// UTF-8 and a test item that never closes are refused. Every copied file is
/// checked against `black`, and the scoreboard and paths against its
/// answers, before any is written, so a refusal leaves nothing under `out`.
/// Returns the published paths, relative to `out`, sorted.
pub fn stage_with(
    day: u8,
    solutions: &[Solution],
    scoreboard: &str,
    black: &Blacklist,
    out: &Path,
) -> Result<Vec<PathBuf>, Error> {
    let files = gather(day, solutions, scoreboard, black)?;
    write_staged(out, day, &files)?;
    Ok(files.keys().map(PathBuf::from).collect())
}

/// Writes `files`, each at its path below `out`. A write that fails removes
/// the day's directory again, so nothing half written is left.
pub(crate) fn write_staged(out: &Path, day: u8, files: &BTreeMap<String, Vec<u8>>) -> Result<(), Error> {
    if let Err(e) = write_all(out, files) {
        let _ = fs::remove_dir_all(out.join(format!("2026/day-{day:02}")));
        return Err(e);
    }
    Ok(())
}

/// What [`stage_with`] publishes, read and checked in memory: each path
/// relative to `out`, with `/`, and its contents.
pub(crate) fn gather(
    day: u8,
    solutions: &[Solution],
    scoreboard: &str,
    black: &Blacklist,
) -> Result<BTreeMap<String, Vec<u8>>, Error> {
    check_day(day)?;
    let day_dir = format!("2026/day-{day:02}");

    let mut files: BTreeMap<String, Vec<u8>> = BTreeMap::new();
    check_text("the scoreboard", scoreboard, &black.answers)?;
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

        let code = code_files(&s.crate_dir)?;
        if code.is_empty() {
            return Err(Error::Solution(format!("{} has no file under a src/", s.crate_dir.display())));
        }
        for (rel, bytes) in code {
            let published = format!("{day_dir}/{}/{rel}", s.rig);
            check_text(&format!("the path {published}"), &format!("{}/{rel}", s.rig), &black.answers)?;
            black.check(&published, &bytes)?;
            files.insert(published, bytes);
        }
    }
    Ok(files)
}

/// The files of the crate at `crate_dir` that may pass, each at its path
/// below the crate: every file under a `src/`, found as [`walk`] finds them,
/// each `.rs` file without its `#[cfg(test)]` items, and no file only test
/// code declares. A crate that is not a directory, a `.rs` file that is not
/// UTF-8 and a test item that never closes are errors.
pub(crate) fn code_files(crate_dir: &Path) -> Result<Vec<(String, Vec<u8>)>, Error> {
    let meta =
        fs::symlink_metadata(crate_dir).map_err(|e| Error::Solution(format!("{}: {e}", crate_dir.display())))?;
    if !meta.is_dir() {
        return Err(Error::Solution(format!("{} is not a directory", crate_dir.display())));
    }
    let mut found = Vec::new();
    walk(crate_dir, "", false, &mut found)?;
    publishable(found)
}

/// The first check a line's code fails, if any: an accepted answer in a
/// file's published path, then each file against `black`, in path order.
pub(crate) fn failed_check(rig: &str, code: &[(String, Vec<u8>)], black: &Blacklist) -> Option<Check> {
    code.iter().find_map(|(rel, bytes)| {
        if contains_answer(format!("{rig}/{rel}").as_bytes(), &black.answers) {
            Some(Check::Answer)
        } else {
            black.find(bytes)
        }
    })
}

/// Reads one crate's `found` files and returns what of them may pass: each
/// `.rs` file without its `#[cfg(test)]` items, and no file that only test
/// code declares.
fn publishable(found: Vec<(String, PathBuf)>) -> Result<Vec<(String, Vec<u8>)>, Error> {
    let mut files = Vec::new();
    let mut decls = Vec::new();
    for (rel, path) in found {
        let bytes = fs::read(&path).map_err(|e| Error::Io(format!("reading {}: {e}", path.display())))?;
        if !rel.ends_with(".rs") {
            files.push((rel, bytes));
            continue;
        }
        let src = String::from_utf8(bytes).map_err(|_| Error::Solution(format!("{} is not UTF-8", path.display())))?;
        let stripped = strip(&src)
            .map_err(|_| Error::Solution(format!("{}: a #[cfg(test)] item never closes", path.display())))?;
        decls.push((rel.clone(), stripped.mods));
        files.push((rel, stripped.text.into_bytes()));
    }
    let left_out = test_only(&decls);
    files.retain(|(rel, _)| !left_out.contains(rel));
    Ok(files)
}

/// The files that only test code declares: each is the target of a
/// `#[cfg(test)]` declaration, or of a declaration in a file that is itself
/// test-only, and of no other. `decls` holds each `.rs` file's declarations.
fn test_only(decls: &[(String, Vec<ModDecl>)]) -> BTreeSet<String> {
    let mut left_out = BTreeSet::new();
    loop {
        let mut test = BTreeSet::new();
        let mut plain = BTreeSet::new();
        for (file, mods) in decls {
            let dir = module_dir(file);
            for m in mods {
                let set = if m.test || left_out.contains(file) { &mut test } else { &mut plain };
                let base = format!("{dir}/{}", m.path.join("/"));
                set.insert(format!("{base}.rs"));
                set.insert(format!("{base}/mod.rs"));
            }
        }
        let next: BTreeSet<String> = test.difference(&plain).cloned().collect();
        if next == left_out {
            return left_out;
        }
        left_out = next;
    }
}

/// The directory where a file's `mod NAME;` declarations find their files:
/// its own for a crate root or a `mod.rs`, else one named after the file.
fn module_dir(file: &str) -> String {
    let (dir, name) = file.rsplit_once('/').unwrap_or(("", file));
    let root = matches!(name, "lib.rs" | "main.rs" | "mod.rs") || format!("/{dir}").ends_with("/src/bin");
    if root { dir.to_string() } else { format!("{dir}/{}", name.trim_end_matches(".rs")) }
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

    fn put_text(root: &Path, rel: &str, text: &str) {
        let p = root.join(rel);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, text).unwrap();
    }

    fn sol(rig: &str, crate_dir: PathBuf) -> Solution {
        Solution { rig: rig.into(), crate_dir }
    }

    #[test]
    fn test_items_leave_rs_files_only_and_an_answer_inside_one_does_not_leak() {
        let c = tmp("strip-crate");
        put_text(&c, "src/main.rs", "fn main() {}\n#[cfg(test)]\nmod tests {\n    const A: &str = \"4001111\";\n}\n");
        put_text(&c, "src/notes.txt", "#[cfg(test)]\nmod tests {}\n");
        let out = tmp("strip-out");
        stage(4, &[sol("rig-a", c)], "board\n", &["4001111".into()], &out).unwrap();
        let read = |rel: &str| fs::read_to_string(out.join("2026/day-04/rig-a").join(rel)).unwrap();
        assert_eq!(read("src/main.rs"), "fn main() {}\n");
        assert_eq!(read("src/notes.txt"), "#[cfg(test)]\nmod tests {}\n");
    }

    #[test]
    fn a_test_item_that_never_closes_or_a_source_that_is_not_utf8_refuses_the_publication() {
        let c = tmp("unclosed-crate");
        put_text(&c, "src/main.rs", "fn main() {}\n");
        put_text(&c, "src/lib.rs", "#[cfg(test)]\nmod tests {\n");
        let out = tmp("unclosed-out");
        let err = stage(4, &[sol("rig-a", c)], "board\n", &[], &out).unwrap_err();
        assert!(matches!(err, Error::Solution(_)), "{err:?}");
        assert!(staged(&out).is_empty());
        let c = tmp("latin1-crate");
        fs::create_dir_all(c.join("src")).unwrap();
        fs::write(c.join("src/main.rs"), b"// caf\xe9\nfn main() {}\n").unwrap();
        let err = stage(4, &[sol("rig-a", c)], "board\n", &[], &out).unwrap_err();
        assert!(matches!(err, Error::Solution(_)), "{err:?}");
        assert!(staged(&out).is_empty());
    }

    #[test]
    fn a_file_that_only_cfg_test_declarations_reach_is_left_out() {
        let a = tmp("decl-a");
        for (rel, text) in [
            ("w/src/lib.rs", "#[cfg(test)]\nmod tests;\nmod foo;\n#[cfg(test)]\nmod both;\nmod inline {\n    #[cfg(test)]\n    mod deep;\n}\n"),
            ("w/src/main.rs", "mod both;\n"),
            ("w/src/both.rs", "// declared plainly in main.rs\n"),
            ("w/src/tests.rs", "mod fixtures;\n"),
            ("w/src/tests/fixtures.rs", "// reached only through tests.rs\n"),
            ("w/src/foo.rs", "#[cfg(test)]\nmod helper;\n"),
            ("w/src/foo/helper.rs", "// foo's test helper\n"),
            ("w/src/helper.rs", "// declared by nothing\n"),
            ("w/src/inline/deep/mod.rs", "// a mod.rs under an inline module\n"),
            ("w/src/bin/x.rs", "#[cfg(test)]\nmod util;\nfn main() {}\n"),
            ("w/src/bin/util.rs", "// a bin's test module\n"),
            ("v/src/lib.rs", "mod tests;\n"),
            ("v/src/tests.rs", "// declared without cfg(test)\n"),
        ] {
            put_text(&a, rel, text);
        }
        let b = tmp("decl-b");
        put_text(&b, "src/bin/y.rs", "#[cfg(test)]\nmod t;\nfn main() {}\n");
        put_text(&b, "src/bin/t.rs", "// y's test module\n");
        put_text(&b, "src/main.rs", "fn main() {}\n");
        let out = tmp("decl-out");
        stage(4, &[sol("rig-a", a), sol("rig-b", b)], "board\n", &[], &out).unwrap();
        let want = [
            "2026/day-04/rig-a/v/src/lib.rs",
            "2026/day-04/rig-a/v/src/tests.rs",
            "2026/day-04/rig-a/w/src/bin/x.rs",
            "2026/day-04/rig-a/w/src/both.rs",
            "2026/day-04/rig-a/w/src/foo.rs",
            "2026/day-04/rig-a/w/src/helper.rs",
            "2026/day-04/rig-a/w/src/lib.rs",
            "2026/day-04/rig-a/w/src/main.rs",
            "2026/day-04/rig-b/src/bin/y.rs",
            "2026/day-04/rig-b/src/main.rs",
            "2026/day-04/scoreboard.md",
        ];
        assert_eq!(staged(&out), want);
    }

    #[test]
    fn examples_and_input_are_checked_in_every_published_file_after_the_test_items_go() {
        let page = "<pre><code>ex-one\nex-two\n</code></pre>";
        let black = Blacklist::new(&[], &[page], "in-1\nin-2\nin-3\n");
        let c = tmp("black-crate");
        put_text(&c, "src/main.rs", "fn main() {}\n#[cfg(test)]\nmod tests {\n    // ex-one\n    // ex-two\n}\n");
        let out = tmp("black-out");
        stage_with(4, &[sol("rig-a", c.clone())], "board\n", &black, &out).unwrap();
        put_text(&c, "src/example.txt", "ex-one\nex-two\n");
        let out = tmp("black-out2");
        let err = stage_with(4, &[sol("rig-a", c.clone())], "board\n", &black, &out).unwrap_err();
        assert!(matches!(err, Error::Leak(_)), "{err:?}");
        assert!(staged(&out).is_empty());
        fs::remove_file(c.join("src/example.txt")).unwrap();
        put_text(&c, "src/lib.rs", "// in-1\n// in-2\n// in-3\n");
        let err = stage_with(4, &[sol("rig-a", c)], "board\n", &black, &out).unwrap_err();
        assert!(matches!(err, Error::Leak(_)), "{err:?}");
        // Without the cache's text, the same files pass.
        let out = tmp("black-out3");
        let c = tmp("black-crate");
        put_text(&c, "src/lib.rs", "// in-1\n// in-2\n// in-3\n// ex-one\n// ex-two\n");
        stage(4, &[sol("rig-a", c)], "board\n", &[], &out).unwrap();
    }

    #[test]
    fn a_lines_code_fails_the_first_check_it_meets_in_path_order() {
        let black = Blacklist::new(&["4001111".into()], &["<pre><code>ex-one\nex-two\n</code></pre>"], "in-1\nin-2\nin-3\n");
        let f = |rel: &str, text: &str| (rel.to_string(), text.as_bytes().to_vec());
        assert_eq!(failed_check("rig-a", &[], &black), None);
        assert_eq!(failed_check("rig-a", &[f("src/main.rs", "fn main() {}\n")], &black), None);
        let both = [f("src/a.rs", "// ex-one\n// ex-two\n"), f("src/b.rs", "4001111")];
        assert_eq!(failed_check("rig-a", &both, &black), Some(Check::ExampleBlock));
        assert_eq!(failed_check("rig-a", &[f("src/a.rs", "in-1\nin-2\nin-3\n")], &black), Some(Check::InputRun));
        assert_eq!(failed_check("rig-a", &[f("src/a.rs", "x 4001111 y")], &black), Some(Check::Answer));
        assert_eq!(failed_check("rig-a", &[f("d4001111/src/a.rs", "fn a() {}")], &black), Some(Check::Answer));
        assert_eq!(failed_check("rig-4001111", &[f("src/a.rs", "fn a() {}")], &black), Some(Check::Answer));
    }

    #[test]
    fn a_crate_with_no_src_has_no_code_files_and_a_missing_one_is_an_error() {
        let c = tmp("code-files");
        put(&c, "PLAN.md");
        put(&c, "vendor/x/src/lib.rs");
        assert!(code_files(&c).unwrap().is_empty());
        put(&c, "w/src/lib.rs");
        assert_eq!(code_files(&c).unwrap(), [("w/src/lib.rs".to_string(), b"// w/src/lib.rs\n".to_vec())]);
        assert!(matches!(code_files(&c.join("gone")), Err(Error::Solution(_))));
        assert!(matches!(code_files(&c.join("PLAN.md")), Err(Error::Solution(_))));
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
