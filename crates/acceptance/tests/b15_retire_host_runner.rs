//! Acceptance tests for B-15: retire the acceptance crate's host runner
//! (docs/plan.md#acceptance-suite). Standard library only.
//!
//! The spec says the runner never executes a binary on the host: it builds a
//! container command and the caller runs it. So `run_suite`,
//! `run_suite_with_real` and every use of `std::process` leave the crate's
//! source, and the B-02 tests that ran shell scripts through them are gone.
//! What stays public and is tested here: the container command, the stop
//! command, `OUTPUT_CAP`, and the `Report`, `CaseResult` and `Outcome` types
//! (the controller builds them from its own container runs), whose pub fields
//! these tests construct directly.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

use acceptance::{
    Bounds, CaseResult, OUTPUT_CAP, Outcome, Report, Suite, container_command,
    container_stop_command,
};

fn src_files() -> Vec<(PathBuf, String)> {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut out = Vec::new();
    let mut stack = vec![dir];
    while let Some(d) = stack.pop() {
        for e in fs::read_dir(&d).unwrap() {
            let p = e.unwrap().path();
            if p.is_dir() {
                stack.push(p);
            } else if p.extension().is_some_and(|x| x == "rs") {
                let text = fs::read_to_string(&p).unwrap();
                out.push((p, text));
            }
        }
    }
    assert!(!out.is_empty());
    out
}

/// Source lines that are code, not comments.
fn code_lines(text: &str) -> Vec<&str> {
    text.lines().filter(|l| !l.trim_start().starts_with("//")).collect()
}

// ---------- the host runner is gone ----------

#[test]
fn no_source_file_defines_or_exports_a_host_runner() {
    for (p, text) in src_files() {
        for l in code_lines(&text) {
            assert!(
                !l.contains("run_suite"),
                "{} still has a host runner: {l}",
                p.display()
            );
        }
    }
}

#[test]
fn the_crate_never_spawns_a_process() {
    for (p, text) in src_files() {
        for l in code_lines(&text) {
            for needle in ["std::process", "process::Command", "Command::new", ".spawn()"] {
                assert!(!l.contains(needle), "{} runs a process: {l}", p.display());
            }
        }
    }
}

#[test]
fn no_test_in_the_crate_runs_a_binary_through_the_crate() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests");
    let me = file!().rsplit('/').next().unwrap().to_string();
    for e in fs::read_dir(dir).unwrap() {
        let p = e.unwrap().path();
        if p.file_name().unwrap().to_string_lossy() == me {
            continue;
        }
        let text = fs::read_to_string(&p).unwrap();
        assert!(!text.contains("run_suite"), "{} uses the host runner", p.display());
        assert!(!text.contains("PermissionsExt"), "{} still writes scripts", p.display());
    }
}

// ---------- what stays: report types and the output cap ----------

fn result(name: &str, outcome: Outcome) -> CaseResult {
    CaseResult { name: name.to_string(), outcome }
}

#[test]
fn the_output_cap_is_one_mebibyte() {
    assert_eq!(OUTPUT_CAP, 1024 * 1024);
}

#[test]
fn a_report_passes_only_when_every_case_and_the_real_result_pass() {
    let ok = Report { results: vec![result("01", Outcome::Pass)], real: None };
    assert!(ok.passed());
    let ok = Report {
        results: vec![result("01", Outcome::Pass)],
        real: Some(result("real", Outcome::Pass)),
    };
    assert!(ok.passed());
    for bad in [
        Outcome::Wrong,
        Outcome::TimedOut,
        Outcome::Crashed,
        Outcome::OutputTooLarge,
        Outcome::OutOfBounds,
    ] {
        let r = Report { results: vec![result("01", Outcome::Pass), result("02", bad)], real: None };
        assert!(!r.passed(), "{bad:?} case passed");
        let r = Report {
            results: vec![result("01", Outcome::Pass)],
            real: Some(result("real", bad)),
        };
        assert!(!r.passed(), "{bad:?} real result passed");
    }
}

#[test]
fn the_real_answer_is_still_checked_against_the_bounds_without_a_runner() {
    let b = Bounds::parse("too_high = [\"9223372036854775808\"]\ntoo_low = [\"10\"]\nwrong = [\"50\", \"ABCD\"]\n")
        .unwrap();
    assert!(b.check("51").is_ok());
    assert!(b.check("9223372036854775807").is_ok());
    assert!(b.check("9223372036854775809").is_err());
    assert!(b.check("10").is_err());
    assert!(b.check("50").is_err());
    assert!(b.check("ABCD").is_err());
    assert!(b.check("EFGH").is_ok());
    let _ = Suite::load; // the suite reader stays
}

// ---------- the container command ----------

const GIB4_MB: u64 = 4096;

fn cmd() -> Vec<String> {
    container_command(
        "factory-toolchain:1",
        "acc-run-9",
        Path::new("/work/bin/solution"),
        Path::new("/work/case01"),
        GIB4_MB,
        Duration::from_secs(10),
    )
}

fn value_of(argv: &[String], flags: &[&str]) -> Option<String> {
    for (i, a) in argv.iter().enumerate() {
        for f in flags {
            if a == f {
                return argv.get(i + 1).cloned();
            }
            if let Some(v) = a.strip_prefix(&format!("{f}=")) {
                return Some(v.to_string());
            }
        }
    }
    None
}

#[test]
fn the_command_is_a_docker_run_of_the_image_with_the_binary_and_case_mounted() {
    let c = cmd();
    assert_eq!(c[0], "docker");
    assert_eq!(c[1], "run");
    assert!(c.iter().any(|a| a == "factory-toolchain:1"));
    assert!(c.iter().any(|a| a.contains("/work/bin/solution")));
    assert!(c.iter().any(|a| a.contains("/work/case01")));
    // The binary on the host is never the program.
    assert!(!c[0].contains("solution"));
}

#[test]
fn the_command_has_no_network() {
    let c = cmd();
    let v = value_of(&c, &["--network", "--net"]);
    assert_eq!(v.as_deref(), Some("none"), "{c:?}");
}

#[test]
fn the_command_passes_no_environment() {
    let c = cmd();
    for a in &c {
        assert!(
            a != "-e"
                && a != "--env"
                && a != "--env-file"
                && !a.starts_with("--env=")
                && !a.starts_with("--env-file=")
                && !a.starts_with("-e="),
            "environment passed: {c:?}"
        );
    }
}

#[test]
fn a_4_gib_limit_is_written_as_4_gib() {
    let c = cmd();
    let v = value_of(&c, &["--memory", "-m"]).unwrap_or_else(|| panic!("no memory limit: {c:?}"));
    let v = v.to_lowercase();
    assert!(
        ["4096m", "4096mb", "4g", "4gb", "4294967296"].contains(&v.as_str()),
        "memory limit {v:?} is not 4 GiB"
    );
}

#[test]
fn swap_does_not_raise_the_memory_limit() {
    let c = cmd();
    if let Some(s) = value_of(&c, &["--memory-swap"]) {
        let s = s.to_lowercase();
        assert!(
            ["4096m", "4096mb", "4g", "4gb", "4294967296"].contains(&s.as_str()),
            "swap {s:?} exceeds the memory limit"
        );
    }
}

#[test]
fn the_memory_limit_follows_the_argument() {
    let c = container_command(
        "img",
        "n",
        Path::new("/b"),
        Path::new("/c"),
        64,
        Duration::from_secs(3),
    );
    let v = value_of(&c, &["--memory", "-m"]).unwrap().to_lowercase();
    assert!(["64m", "64mb", "67108864"].contains(&v.as_str()), "{v}");
}

#[test]
fn the_command_is_unprivileged_and_mounts_no_docker_socket() {
    let c = cmd();
    assert!(!c.iter().any(|a| a == "--privileged"));
    assert!(!c.iter().any(|a| a.contains("docker.sock")));
    assert!(!c.iter().any(|a| a.starts_with("--cap-add")));
}

#[test]
fn the_command_names_the_container_so_the_whole_container_can_be_stopped() {
    let c = cmd();
    assert_eq!(value_of(&c, &["--name"]).as_deref(), Some("acc-run-9"), "{c:?}");
    let s = container_stop_command("acc-run-9");
    assert_eq!(s[0], "docker");
    assert!(s.iter().any(|a| a == "kill" || a == "stop" || a == "rm"), "{s:?}");
    assert!(s.iter().any(|a| a == "acc-run-9"), "{s:?}");
}

#[test]
fn the_binary_is_mounted_read_only() {
    let c = cmd();
    let mount = c
        .iter()
        .find(|a| a.contains("/work/bin/solution"))
        .unwrap_or_else(|| panic!("binary not mounted: {c:?}"));
    assert!(
        mount.contains("readonly") || mount.contains("ro") && mount.ends_with(":ro"),
        "{mount}"
    );
}
