//! Acceptance tests for B-81, the two handles (docs/line-backlogs.md, 2.3 and section 5): the
//! controller's handle writes the backlog and controls, the runner's writes only `current.json`,
//! runs, results and status.
//!
//! The check chosen for "the runner's handle offers no way to write the backlog or controls":
//! a `compile_fail` doctest is not available to an integration test, and a type-level probe
//! cannot see an inherent method added later. So the test reads the module's source and lists
//! every `pub fn` in each `impl ... Runner` block, with the traits it implements, and compares
//! them to the allowlist below. Adding any other public method to `Runner` (for example
//! `append` or `write_control`) fails this test; so does implementing a controller-side trait
//! for it. Reads reach `Runner` through `Deref<Target = LineReader>`, which this test does not
//! count, so `LineReader` must hold only reads: its `pub fn` names are checked the same way.
//!
//! API assumed: the module is `crates/factory-core/src/line.rs` or `src/line/*.rs`; `Runner`,
//! `Controller` and `LineReader` are the structs of b81_backlog.rs and b81_files.rs, written as
//! `pub struct Runner`, `impl Runner {` or `impl<...> Runner<...> {`, `impl Trait for Runner {`.
//! The Controller handle has methods of its own (`append`, `write_control`, `write_verdict`).
//! `Runner::open` must not create `backlog.jsonl` or `control.json` (b81_files.rs).

use std::fs;
use std::path::PathBuf;

/// The public methods the runner's handle may have: it opens, and writes its own files.
const RUNNER_MAY: &[&str] = &["open", "set_current", "clear_current", "write_run_file", "write_result", "write_status"];

/// What a read-only handle may have: reads only, no name that writes, appends, sets or removes.
const READER_MAY: &[&str] = &[
    "open", "dir", "ops", "order", "item", "pending", "next", "current", "result", "results", "verdict", "awaiting", "control",
];

fn source() -> String {
    let src = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut text = String::new();
    if let Ok(t) = fs::read_to_string(src.join("line.rs")) {
        text.push_str(&t);
    }
    if let Ok(rd) = fs::read_dir(src.join("line")) {
        let mut paths: Vec<_> = rd.map(|e| e.unwrap().path()).collect();
        paths.sort();
        for p in paths {
            text.push_str(&fs::read_to_string(p).unwrap());
        }
    }
    assert!(!text.is_empty(), "no src/line.rs or src/line/*.rs");
    text
}

/// The `(header, pub fn names)` of each `impl` block whose header names `ty` as its target.
fn impls_of(text: &str, ty: &str) -> Vec<(String, Vec<String>)> {
    let mut found = Vec::new();
    let lines: Vec<&str> = text.lines().collect();
    let mut i = 0;
    while i < lines.len() {
        let l = lines[i].trim();
        let is_impl = l.starts_with("impl");
        // target type: the word after `for ` or after the generics.
        let target = l.split(" for ").nth(1).unwrap_or(l.trim_start_matches("impl"));
        let target = target.trim_start_matches(|c: char| c == '<' || c == ' ');
        let hits = target.contains(&format!("{ty} ")) || target.contains(&format!("{ty}<")) || target.contains(&format!("{ty}{{")) || target.ends_with(ty);
        if is_impl && hits && l.ends_with('{') {
            let mut depth = 0i32;
            let mut names = Vec::new();
            let mut j = i;
            loop {
                let t = lines[j];
                depth += t.matches('{').count() as i32 - t.matches('}').count() as i32;
                if let Some(rest) = t.trim().strip_prefix("pub fn ") {
                    names.push(rest.split(|c: char| c == '(' || c == '<').next().unwrap().to_string());
                }
                if depth <= 0 || j + 1 >= lines.len() {
                    break;
                }
                j += 1;
            }
            found.push((l.to_string(), names));
            i = j;
        }
        i += 1;
    }
    found
}

#[test]
fn the_runner_handle_has_only_the_runner_operations() {
    let text = source();
    let blocks = impls_of(&text, "Runner");
    assert!(!blocks.is_empty(), "no impl block for Runner found");
    let mut all = Vec::new();
    for (header, names) in &blocks {
        assert!(!header.contains("Controller"), "a controller-side trait implemented for Runner: {header}");
        all.extend(names.clone());
    }
    for n in &all {
        assert!(RUNNER_MAY.contains(&n.as_str()), "Runner offers {n:?}, which only the controller's handle may");
    }
    for must in ["open", "set_current", "write_result"] {
        assert!(all.iter().any(|n| n == must), "Runner lacks {must}");
    }
}

#[test]
fn the_shared_reader_holds_only_reads() {
    let text = source();
    let blocks = impls_of(&text, "LineReader");
    assert!(!blocks.is_empty(), "no impl block for LineReader found");
    for (_, names) in &blocks {
        for n in names {
            assert!(READER_MAY.contains(&n.as_str()), "LineReader offers {n:?}, which is not a read");
        }
    }
}

#[test]
fn the_controller_handle_does_write_the_backlog_and_controls() {
    let text = source();
    let all: Vec<String> = impls_of(&text, "Controller").into_iter().flat_map(|(_, n)| n).collect();
    for must in ["open", "append", "write_control", "write_verdict"] {
        assert!(all.iter().any(|n| n == must), "Controller lacks {must}");
    }
}

#[test]
fn the_runner_handle_does_not_deref_to_the_controller() {
    let text = source();
    assert!(!text.contains("Target = Controller"), "a handle that derefs to the controller hands over its writes");
}
