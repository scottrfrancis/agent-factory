//! The build path: the red and green checks of "How a build issue runs",
//! the scope rules, the merge, and `cargo mutants` on the changed crates.

use factory_core::Verdict;
use factory_core::thread::{is_branch, is_build_id, is_hash, is_rig_name, is_test_path};
use serde_json::json;

use crate::puzzle::merge;
use crate::{BuildChecks, BuildJob, BuildOutcome, Change, ChangeKind, Checkout, Error, Gate, Github, Mutant};

/// The build that may delete `seed/`.
const SEED_RETIREMENT: &str = "B-11";
/// The build that may replace earlier acceptance tests.
const TEST_EDIT_EXCEPTION: &str = "B-15";
/// Directories that decide what runs on the hosts and what the rigs are told.
const PROTECTED_DIRS: [&str; 4] = [".github/", "seed/", "images/", "docs/"];
/// Single files with the same role.
const PROTECTED_FILES: [&str; 5] =
    ["CLAUDE.md", "AGENTS.md", ".gitignore", "config/litellm.yaml", "config/proxy-compose.yaml"];
/// Words in a survivor's file or description that place it in a parser, a
/// bound or the runner, which gets a hardening issue.
const CRITICAL_MARKERS: [&str; 6] = ["parse", "bound", "runner", "classify", "filter", "thread.rs"];
/// The steps after the checks pass, each noted in the ledger once done.
const AFTER_ACCEPT: [&str; 4] = ["merged", "closed", "verdict", "hardening"];

/// Whether a build's changes leave its scope: a protected path touched, or
/// an acceptance test that exists on the base commit changed or deleted.
pub fn out_of_scope(id: &str, changes: &[Change]) -> bool {
    changes.iter().any(|c| {
        let protected = PROTECTED_DIRS.iter().any(|d| c.path.starts_with(d))
            || PROTECTED_FILES.contains(&c.path.as_str());
        let seed_retired = id == SEED_RETIREMENT && c.kind == ChangeKind::Deleted && c.path.starts_with("seed/");
        let old_test_touched = c.kind != ChangeKind::Added && id != TEST_EDIT_EXCEPTION && is_crate_test(&c.path);
        (protected && !seed_retired) || old_test_touched
    })
}

/// `crates/<crate>/tests/...`.
fn is_crate_test(path: &str) -> bool {
    path.strip_prefix("crates/")
        .and_then(|rest| rest.split_once('/'))
        .is_some_and(|(krate, rest)| !krate.is_empty() && rest.starts_with("tests/"))
}

/// The crates under `crates/` that a build adds to or modifies, sorted.
pub fn crates_changed(changes: &[Change]) -> Vec<String> {
    let mut crates: Vec<String> = changes
        .iter()
        .filter(|c| c.kind != ChangeKind::Deleted)
        .filter_map(|c| c.path.strip_prefix("crates/")?.split_once('/').map(|(k, _)| k.to_string()))
        .filter(|k| !k.is_empty())
        .collect();
    crates.sort();
    crates.dedup();
    crates
}

/// Whether a surviving mutant sits in a parser, a bound or the runner.
pub fn critical(m: &Mutant) -> bool {
    let text = format!("{} {}", m.file, m.description).to_lowercase();
    CRITICAL_MARKERS.iter().any(|w| text.contains(w))
}

impl Gate {
    /// Checks one build result and merges it when it is red on the base
    /// commit and green on the named commit.
    pub fn check_build(&self, checks: &dyn BuildChecks, gh: &dyn Github, job: &BuildJob) -> Result<BuildOutcome, Error> {
        let mut out = BuildOutcome { verdict: None, merged: false, stopped: false, survivors: Vec::new() };
        if self.stopped() {
            out.stopped = true;
            return Ok(out);
        }
        let tests = validate(job)?;
        let issue = job.issue.to_string();
        let r = &job.result;

        if let Some(line) = self.ledger_find(&["build-accepted", &issue]) {
            // Checked before: finish what an interrupted run started, for
            // the accepted commit only, and never merge twice.
            if line.get(2).map(String::as_str) == Some(r.commit.as_str()) {
                self.finish_build(gh, job, &[])?;
            }
            return Ok(out);
        }

        let head = checks.main_head()?;
        if head != r.base {
            return self.reject(gh, job, out, "mismatch", json!({ "main": head }));
        }
        let changes = checks.changes(&r.base, &r.commit)?;
        if out_of_scope(&job.id, &changes) {
            return self.reject(gh, job, out, "out-of-scope", json!({}));
        }
        if checks.acceptance_passes(Checkout::BaseWithTests, &tests)? {
            return self.reject(gh, job, out, "not-red", json!({}));
        }
        if !checks.workspace_builds(&r.commit)? {
            return self.reject(gh, job, out, "build-failed", json!({}));
        }
        if !checks.acceptance_passes(Checkout::Commit, &tests)? || !checks.workspace_passes(&r.commit)? {
            return self.reject(gh, job, out, "tests-failed", json!({}));
        }

        // A passing suite proves only that the tests pass: mutate the
        // changed crates and record what survives. The merge goes ahead.
        let crates = crates_changed(&changes);
        let mut mutants_error = None;
        if !crates.is_empty() {
            match checks.mutants(&r.commit, &crates) {
                Ok(s) => out.survivors = s,
                Err(e) => mutants_error = Some(e.to_string()),
            }
        }

        self.note(&["build-accepted", &issue, &r.commit])?;
        let survivors: Vec<_> = out
            .survivors
            .iter()
            .map(|m| json!({ "file": m.file, "line": m.line, "description": m.description }))
            .collect();
        self.record(self.build_row(
            job,
            "accepted",
            json!({ "mutated": crates, "survivors": survivors, "mutants_error": mutants_error }),
        ))?;
        out.verdict = Some(self.finish_build(gh, job, &out.survivors)?);
        out.merged = true;
        Ok(out)
    }

    /// Merges, closes, writes the verdict and opens the hardening issue,
    /// skipping any step the ledger says is done.
    fn finish_build(&self, gh: &dyn Github, job: &BuildJob, survivors: &[Mutant]) -> Result<Verdict, Error> {
        let issue = job.issue.to_string();
        let v = verdict(job, "accepted");
        for step in AFTER_ACCEPT {
            if self.ledger_has(&["build-done", &issue, step]) {
                continue;
            }
            match step {
                "merged" => gh.merge_pr(&job.result.branch, &pr_title(job))?,
                "closed" => gh.close_issue(job.issue)?,
                "verdict" => gh.post_comment(job.issue, &v.render())?,
                _ => {
                    let critical: Vec<&Mutant> = survivors.iter().filter(|m| critical(m)).collect();
                    if !critical.is_empty() {
                        let (title, body) = hardening_issue(job, &critical);
                        gh.open_issue(&title, &body)?;
                    }
                }
            }
            self.note(&["build-done", &issue, step])?;
        }
        Ok(v)
    }

    fn reject(
        &self,
        gh: &dyn Github,
        job: &BuildJob,
        mut out: BuildOutcome,
        word: &str,
        detail: serde_json::Value,
    ) -> Result<BuildOutcome, Error> {
        let v = verdict(job, word);
        gh.post_comment(job.issue, &v.render())?;
        self.record(self.build_row(job, word, detail))?;
        out.verdict = Some(v);
        Ok(out)
    }

    fn build_row(&self, job: &BuildJob, result: &str, detail: serde_json::Value) -> serde_json::Value {
        merge(
            json!({
                "kind": "build",
                "issue": job.issue,
                "id": job.id,
                "rig": job.result.rig,
                "branch": job.result.branch,
                "base": job.result.base,
                "commit": job.result.commit,
                "result": result,
            }),
            detail,
        )
    }
}

fn verdict(job: &BuildJob, word: &str) -> Verdict {
    Verdict { commit: job.result.commit.clone(), answer: None, result: word.to_string(), wait_seconds: None }
}

fn pr_title(job: &BuildJob) -> String {
    let rest = job.title.strip_prefix(&format!("{}: ", job.id)).unwrap_or(&job.title);
    format!("feat({}): {rest}", job.id)
}

fn hardening_issue(job: &BuildJob, survivors: &[&Mutant]) -> (String, String) {
    let title = format!("Harden the tests after {}: surviving mutants", job.id);
    let mut body = format!(
        "`cargo mutants` on {} at {} left mutants alive in a parser, a bound or the runner. \
         The build merged; these need tests that kill them.\n\n",
        job.id, job.result.commit
    );
    for m in survivors {
        body.push_str(&format!("- `{}:{}`: {}\n", m.file, m.line, m.description));
    }
    (title, body)
}

/// Checks every field the gate passes to git and `gh`, and returns the test paths.
fn validate(job: &BuildJob) -> Result<Vec<String>, Error> {
    let r = &job.result;
    let ok = r.kind == "build"
        && r.part.is_none()
        && r.answer.is_none()
        && is_build_id(&job.id)
        && is_rig_name(&r.rig)
        && is_branch(&r.branch)
        && r.branch.starts_with("build/")
        && is_hash(&r.base)
        && is_hash(&r.commit);
    let tests: Vec<String> = r.tests.as_deref().unwrap_or_default().split(", ").map(str::to_string).collect();
    if !ok || !tests.iter().all(|t| is_test_path(t)) {
        return Err(Error::Invalid("build result fields fail their patterns".into()));
    }
    Ok(tests)
}

/// Reads `cargo mutants`' `missed.txt`, one survivor a line, as
/// `<file>:<line>:<column>: <description>` (the column is optional).
pub fn parse_missed(text: &str) -> Vec<Mutant> {
    text.lines()
        .filter_map(|l| {
            let (file, rest) = l.trim().split_once(':')?;
            let (line, rest) = rest.split_once(':')?;
            let line: u32 = line.parse().ok()?;
            let rest = match rest.split_once(':') {
                Some((col, desc)) if !col.is_empty() && col.bytes().all(|b| b.is_ascii_digit()) => desc,
                _ => rest,
            };
            let description = rest.trim().to_string();
            (!file.is_empty() && !description.is_empty()).then(|| Mutant { file: file.to_string(), line, description })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn change(path: &str, kind: ChangeKind) -> Change {
        Change { path: path.into(), kind }
    }

    #[test]
    fn missed_lines_parse_with_or_without_a_column() {
        let text = "crates/a/src/lib.rs:12:5: replace >= with > in f\ncrates/b/src/x.rs:7: replace g -> bool with true\n\nnoise\n";
        assert_eq!(
            parse_missed(text),
            vec![
                Mutant { file: "crates/a/src/lib.rs".into(), line: 12, description: "replace >= with > in f".into() },
                Mutant { file: "crates/b/src/x.rs".into(), line: 7, description: "replace g -> bool with true".into() },
            ]
        );
    }

    #[test]
    fn the_proxy_config_is_protected_but_other_config_is_not() {
        assert!(out_of_scope("B-07", &[change("config/proxy-compose.yaml", ChangeKind::Modified)]));
        assert!(!out_of_scope("B-07", &[change("config/rigs.toml", ChangeKind::Added)]));
    }

    #[test]
    fn b11_may_delete_seed_but_not_edit_it() {
        assert!(!out_of_scope("B-11", &[change("seed/gate.sh", ChangeKind::Deleted)]));
        assert!(out_of_scope("B-11", &[change("seed/gate.sh", ChangeKind::Modified)]));
    }

    #[test]
    fn only_crates_with_added_or_modified_files_are_mutated() {
        let changes = [
            change("crates/b/src/lib.rs", ChangeKind::Modified),
            change("crates/a/src/lib.rs", ChangeKind::Added),
            change("crates/c/src/old.rs", ChangeKind::Deleted),
            change("crates/a/tests/t.rs", ChangeKind::Added),
            change("Cargo.toml", ChangeKind::Modified),
        ];
        assert_eq!(crates_changed(&changes), vec!["a".to_string(), "b".to_string()]);
    }

    #[test]
    fn survivors_in_parsers_bounds_and_runners_are_critical() {
        let m = |file: &str, d: &str| Mutant { file: file.into(), line: 1, description: d.into() };
        assert!(critical(&m("crates/acceptance/src/bounds.rs", "x")));
        assert!(critical(&m("crates/factory-core/src/thread.rs", "x")));
        assert!(critical(&m("crates/x/src/lib.rs", "replace parse_part -> Option<u8> with None")));
        assert!(!critical(&m("crates/x/src/lib.rs", "replace + with - in total")));
    }
}
