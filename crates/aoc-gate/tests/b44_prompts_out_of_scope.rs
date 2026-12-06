//! Acceptance tests for B-44, gate side (docs/plan.md#prompt-layers): the gate answers
//! `out-of-scope` to a build that changes a file under `prompts/`, as for `docs/` and `images/`.
//! `prompts/` is edited by hand only, since the prompts are the experiment's conditions.

use aoc_gate::{Change, ChangeKind, out_of_scope};

fn change(path: &str, kind: ChangeKind) -> Change {
    Change { path: path.into(), kind }
}

#[test]
fn a_build_that_adds_changes_or_deletes_a_prompt_file_is_out_of_scope() {
    for path in [
        "prompts/recipe/plan.md",
        "prompts/recipe/build.md",
        "prompts/recipe/validator.md",
        "prompts/harness/claude-code.md",
        "prompts/model/glm-5.4.toml",
        "prompts/user/pi.md",
        "prompts/model/new-model.md",
        "prompts/notes.txt",
    ] {
        for kind in [ChangeKind::Added, ChangeKind::Modified, ChangeKind::Deleted] {
            assert!(out_of_scope("B-44", &[change(path, kind)]), "{path} {kind:?}");
            assert!(out_of_scope("B-50", &[change(path, kind)]), "{path} {kind:?}");
            // One protected change among ordinary ones is enough.
            let mixed = [change("crates/controller/src/lib.rs", ChangeKind::Modified), change(path, kind)];
            assert!(out_of_scope("B-50", &mixed), "{path} {kind:?}");
        }
    }
}

#[test]
fn paths_that_only_look_like_prompts_are_in_scope() {
    for path in [
        "crates/controller/src/prompts.rs",
        "crates/controller/prompts/x.md",
        "prompts.md",
        "promptsx/a.md",
        "docs/prompts/a.md.rs",
    ] {
        // `docs/` stays protected; the others are ordinary paths.
        let want = path.starts_with("docs/");
        assert_eq!(out_of_scope("B-50", &[change(path, ChangeKind::Added)]), want, "{path}");
    }
}
