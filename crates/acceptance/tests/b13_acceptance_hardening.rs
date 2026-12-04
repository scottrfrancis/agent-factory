//! Acceptance tests for B-13: harden the acceptance suite
//! (docs/plan.md#acceptance-suite): integers of any size, bounds checked by
//! the runner, and the runner's container command. Standard library only.
//! Unix only, since the tested binaries are shell scripts.
//!
//! These tests extend the API fixed by `b02_acceptance_suite.rs`, which keeps
//! passing. New public items:
//!
//! * `Bounds::low_bound(&self) -> Option<String>` and
//!   `Bounds::high_bound(&self) -> Option<String>`: the largest too-low and
//!   the smallest too-high answer as decimal text, for integers of any size
//!   (`low()` and `high()` stay as they are, for values that fit `i64`).
//! * Numeric answers and bounds are decimal integers: an optional `-` and 1 to
//!   64 digits, compared by sign, length and digits. `Bounds::check` and
//!   `Bounds::parse` never go through a fixed-width integer. `Bounds::parse`
//!   fails when a `too_high` or `too_low` entry is not such an integer.
//!   `wrong` entries may be any text.
//! * `acceptance::run_suite_with_real(binary, suite, limit, real_input: &str)
//!   -> Result<Report, E>` runs every case like `run_suite`, then runs the
//!   binary once more on the real input (as `input.txt`), and checks its
//!   trimmed output with `suite.bounds.check`. `Report` gains
//!   `real: Option<CaseResult>` (None from `run_suite`; Some from
//!   `run_suite_with_real`, with name "real"). A real answer that fails the
//!   check has `Outcome::OutOfBounds`, and `passed()` is then false.
//! * `acceptance::OUTPUT_CAP: usize` is 1 MiB. A binary whose stdout exceeds it
//!   does not get `Outcome::Pass`, even when the trimmed output would match.
//! * `acceptance::container_command(image: &str, name: &str, binary: &Path,
//!   case_dir: &Path, memory_mb: u64, limit: Duration) -> Vec<String>` is the
//!   argv (program first) that runs `binary` on the case in a container of
//!   `image`. `acceptance::container_stop_command(name: &str) -> Vec<String>`
//!   is the argv that stops that whole container at the time limit. Tests
//!   inspect both and never start Docker.
//! * `Suite::load` does not follow symlinks: a symlinked `.input`,
//!   `.expected` or `bounds.toml` is an error.

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Duration;

use acceptance::{
    Bounds, OUTPUT_CAP, Outcome, Rejection, Suite, container_command, container_stop_command,
    run_suite, run_suite_with_real,
};

static EXEC: Mutex<()> = Mutex::new(());
static N: AtomicU32 = AtomicU32::new(0);

fn tmp() -> PathBuf {
    let d = std::env::temp_dir().join(format!(
        "b13-acceptance-{}-{}",
        std::process::id(),
        N.fetch_add(1, Ordering::SeqCst)
    ));
    fs::create_dir_all(&d).unwrap();
    d
}

fn make_suite(pairs: &[(&str, &str, &str)], bounds: &str) -> PathBuf {
    let d = tmp();
    for (n, i, e) in pairs {
        fs::write(d.join(format!("{n}.input")), i).unwrap();
        fs::write(d.join(format!("{n}.expected")), e).unwrap();
    }
    fs::write(d.join("bounds.toml"), bounds).unwrap();
    d
}

fn script(body: &str) -> PathBuf {
    let p = tmp().join("bin.sh");
    fs::write(&p, format!("#!/bin/sh\n{body}\n")).unwrap();
    fs::set_permissions(&p, fs::Permissions::from_mode(0o755)).unwrap();
    p
}

fn real_run(bounds: &str, real_input: &str) -> acceptance::Report {
    let _g = EXEC.lock().unwrap_or_else(|e| e.into_inner());
    let d = make_suite(&[("01", "1\n", "1\n")], bounds);
    let s = Suite::load(&d).unwrap();
    run_suite_with_real(&script("cat input.txt"), &s, Duration::from_secs(10), real_input)
        .expect("runner runs")
}

fn b(toml: &str) -> Bounds {
    Bounds::parse(toml).expect("bounds parse")
}

const TWO63: &str = "9223372036854775808";
const TWO63_PLUS1: &str = "9223372036854775809";
const I64_MAX: &str = "9223372036854775807";

// ---------- integers of any size ----------

#[test]
fn an_answer_above_2_63_is_checked_against_a_too_high_bound() {
    let bd = b(&format!("too_high = [\"{TWO63}\"]\n"));
    assert!(bd.check(I64_MAX).is_ok());
    assert!(bd.check(TWO63).is_err());
    assert!(bd.check(TWO63_PLUS1).is_err());
    assert!(bd.check("99999999999999999999999").is_err());
    assert_eq!(bd.high_bound().as_deref(), Some(TWO63));
}

#[test]
fn an_answer_above_2_63_is_checked_against_a_too_low_bound() {
    let bd = b(&format!("too_low = [\"{TWO63}\"]\n"));
    assert!(bd.check(TWO63).is_err());
    assert!(bd.check(I64_MAX).is_err());
    assert!(bd.check("5").is_err());
    assert!(bd.check(TWO63_PLUS1).is_ok());
    assert!(bd.check("100000000000000000000000").is_ok());
    assert_eq!(bd.low_bound().as_deref(), Some(TWO63));
}

#[test]
fn big_bounds_arriving_out_of_order_use_the_extremes() {
    let mut bd = Bounds::default();
    for a in ["30000000000000000000", TWO63, "9223372036854775810"] {
        bd.record(Rejection::TooHigh, a);
    }
    for a in ["12345678901234567890", "99", "100", "12345678901234567891"] {
        bd.record(Rejection::TooLow, a);
    }
    assert_eq!(bd.high_bound().as_deref(), Some(TWO63));
    assert_eq!(bd.low_bound().as_deref(), Some("12345678901234567891"));
    assert!(bd.check("12345678901234567892").is_err()); // above the high bound
    assert!(bd.check("12345678901234567891").is_err());
    assert!(bd.check(TWO63).is_err());
}

#[test]
fn comparison_is_by_length_before_digits() {
    let bd = b("too_low = [\"99\", \"100\"]\ntoo_high = [\"1000\", \"999\"]\n");
    assert_eq!(bd.low_bound().as_deref(), Some("100"));
    assert_eq!(bd.high_bound().as_deref(), Some("999"));
    assert!(bd.check("101").is_ok());
    assert!(bd.check("998").is_ok());
    assert!(bd.check("99").is_err());
    assert!(bd.check("1000").is_err());
}

#[test]
fn negative_bounds_compare_by_sign() {
    let bd = b("too_low = [\"-100\", \"-20\", \"-9\"]\ntoo_high = [\"-3\", \"7\"]\n");
    assert_eq!(bd.low_bound().as_deref(), Some("-9"));
    assert_eq!(bd.high_bound().as_deref(), Some("-3"));
    assert!(bd.check("-4").is_ok());
    assert!(bd.check("-9").is_err());
    assert!(bd.check("-3").is_err());
    assert!(bd.check("-99").is_err());
    assert!(bd.check("0").is_err());
}

#[test]
fn huge_negative_bounds_work() {
    let neg = "-9223372036854775809";
    let bd = b(&format!("too_low = [\"{neg}\"]\n"));
    assert!(bd.check("-9223372036854775810").is_err());
    assert!(bd.check(neg).is_err());
    assert!(bd.check("-9223372036854775808").is_ok());
    assert!(bd.check("0").is_ok());
}

#[test]
fn sixty_four_digits_are_accepted_and_compared() {
    let hi = "9".repeat(64);
    let lo = format!("{}8", "9".repeat(63));
    let bd = b(&format!("too_high = [\"{hi}\"]\ntoo_low = [\"-{hi}\"]\n"));
    assert!(bd.check(&lo).is_ok());
    assert!(bd.check(&hi).is_err());
    assert!(bd.check(&format!("-{lo}")).is_ok());
    assert!(bd.check(&format!("-{hi}")).is_err());
    assert_eq!(bd.high_bound().as_deref(), Some(hi.as_str()));
}

#[test]
fn an_exactly_rejected_big_answer_is_excluded() {
    let mut bd = Bounds::default();
    bd.record(Rejection::Wrong, "123456789012345678901234567890");
    assert!(bd.check("123456789012345678901234567890").is_err());
    assert!(bd.check("123456789012345678901234567891").is_ok());
}

#[test]
fn bounds_with_big_values_round_trip() {
    let mut bd = Bounds::default();
    bd.record(Rejection::TooHigh, TWO63_PLUS1);
    bd.record(Rejection::TooLow, "-9223372036854775809");
    let back = Bounds::parse(&bd.render()).unwrap();
    assert_eq!(back, bd);
    assert_eq!(back.high_bound().as_deref(), Some(TWO63_PLUS1));
    assert_eq!(back.low_bound().as_deref(), Some("-9223372036854775809"));
}

#[test]
fn a_non_numeric_answer_still_ignores_big_bounds() {
    let mut bd = b(&format!("too_high = [\"{TWO63}\"]\ntoo_low = [\"5\"]\n"));
    bd.record(Rejection::Wrong, "ABCD");
    assert!(bd.check("EFGH").is_ok());
    assert!(bd.check("ABCD").is_err());
}

// ---------- malformed bounds ----------

#[test]
fn a_malformed_bound_makes_bounds_toml_invalid() {
    let too_long = "1".repeat(65);
    let bad = [
        "12a", "", " ", "-", "--5", "+5", "1.5", "0x10", "1e5", "1_000", "٣", "five", "- 5",
        too_long.as_str(),
    ];
    for v in bad {
        for key in ["too_high", "too_low"] {
            let text = format!("{key} = [\"{v}\"]\n");
            assert!(Bounds::parse(&text).is_err(), "accepted {text:?}");
            let text = format!("{key} = [\"7\", \"{v}\"]\n");
            assert!(Bounds::parse(&text).is_err(), "accepted {text:?}");
        }
    }
    let neg_too_long = format!("-{}", "1".repeat(65));
    assert!(Bounds::parse(&format!("too_low = [\"{neg_too_long}\"]\n")).is_err());
}

#[test]
fn a_malformed_bound_makes_the_suite_invalid() {
    let d = make_suite(&[("01", "1", "1")], "too_high = [\"12a\"]\n");
    assert!(Suite::load(&d).is_err());
}

#[test]
fn a_wrong_entry_may_be_any_text() {
    let bd = b("wrong = [\"ABCD\", \"1,2,3\", \"12a\"]\n");
    assert!(bd.check("12a").is_err());
    assert!(bd.check("ZZ").is_ok());
}

// ---------- the runner checks the real answer ----------

#[test]
fn a_real_answer_inside_the_range_passes() {
    let r = real_run("too_high = [\"100\"]\ntoo_low = [\"10\"]\nwrong = [\"50\"]\n", "51\n");
    assert!(r.passed());
    assert!(r.results.iter().all(|c| c.outcome == Outcome::Pass));
    assert_eq!(r.real.as_ref().unwrap().outcome, Outcome::Pass);
}

#[test]
fn a_real_answer_above_a_too_high_bound_fails_the_suite() {
    let r = real_run("too_high = [\"100\"]\n", "100\n");
    assert!(r.results.iter().all(|c| c.outcome == Outcome::Pass));
    assert!(!r.passed());
    assert_eq!(r.real.as_ref().unwrap().outcome, Outcome::OutOfBounds);
}

#[test]
fn a_real_answer_below_a_too_low_bound_fails_the_suite() {
    let r = real_run("too_low = [\"10\"]\n", "3\n");
    assert!(!r.passed());
    assert_eq!(r.real.as_ref().unwrap().outcome, Outcome::OutOfBounds);
}

#[test]
fn a_real_answer_already_rejected_fails_the_suite() {
    let r = real_run("wrong = [\"50\", \"ABCD\"]\n", "50\n");
    assert!(!r.passed());
    assert_eq!(r.real.as_ref().unwrap().outcome, Outcome::OutOfBounds);
    let r = real_run("wrong = [\"50\", \"ABCD\"]\n", "ABCD\n");
    assert!(!r.passed());
}

#[test]
fn a_non_numeric_real_answer_only_has_to_differ_from_rejected_answers() {
    let r = real_run("too_high = [\"100\"]\nwrong = [\"ABCD\"]\n", "EFGH\n");
    assert!(r.passed());
}

#[test]
fn a_real_answer_above_2_63_fails_a_too_high_bound_in_the_runner() {
    let r = real_run(&format!("too_high = [\"{TWO63}\"]\n"), &format!("{TWO63_PLUS1}\n"));
    assert!(!r.passed());
    assert_eq!(r.real.as_ref().unwrap().outcome, Outcome::OutOfBounds);
    let r = real_run(&format!("too_high = [\"{TWO63}\"]\n"), &format!("{I64_MAX}\n"));
    assert!(r.passed());
}

#[test]
fn run_suite_without_a_real_input_has_no_real_result() {
    let _g = EXEC.lock().unwrap_or_else(|e| e.into_inner());
    let d = make_suite(&[("01", "1", "1")], "");
    let s = Suite::load(&d).unwrap();
    let r = run_suite(&script("cat input.txt"), &s, Duration::from_secs(10)).unwrap();
    assert!(r.real.is_none());
    assert!(r.passed());
}

// ---------- output cap ----------

#[test]
fn the_output_cap_is_one_mebibyte() {
    assert_eq!(OUTPUT_CAP, 1024 * 1024);
}

#[test]
fn output_over_the_cap_is_not_a_pass() {
    let _g = EXEC.lock().unwrap_or_else(|e| e.into_inner());
    let d = make_suite(&[("01", "x", "5")], "");
    let s = Suite::load(&d).unwrap();
    let bin = script("printf 5; head -c 2097152 /dev/zero | tr '\\0' ' '");
    let r = run_suite(&bin, &s, Duration::from_secs(20)).unwrap();
    assert!(!r.passed());
    assert_ne!(r.results[0].outcome, Outcome::Pass);
}

#[test]
fn output_under_the_cap_still_passes() {
    let _g = EXEC.lock().unwrap_or_else(|e| e.into_inner());
    let d = make_suite(&[("01", "x", "5")], "");
    let s = Suite::load(&d).unwrap();
    let bin = script("printf 5; head -c 500000 /dev/zero | tr '\\0' ' '");
    let r = run_suite(&bin, &s, Duration::from_secs(20)).unwrap();
    assert!(r.passed());
}

// ---------- symlinks ----------

#[test]
fn a_symlinked_input_expected_or_bounds_is_an_error() {
    let outside = tmp().join("outside");
    fs::write(&outside, "1").unwrap();
    for victim in ["01.input", "01.expected", "bounds.toml"] {
        let d = make_suite(&[("01", "1", "1")], "");
        fs::remove_file(d.join(victim)).unwrap();
        std::os::unix::fs::symlink(&outside, d.join(victim)).unwrap();
        assert!(Suite::load(&d).is_err(), "followed a symlink for {victim}");
    }
}

// ---------- the container command ----------

fn cmd() -> Vec<String> {
    container_command(
        "factory-toolchain:1",
        "acc-run-7",
        Path::new("/work/bin/solution"),
        Path::new("/work/case01"),
        512,
        Duration::from_secs(10),
    )
}

fn has_pair(argv: &[String], flag: &str, value: &str) -> bool {
    argv.windows(2).any(|w| w[0] == flag && w[1] == value)
        || argv.iter().any(|a| a == &format!("{flag}={value}"))
}

#[test]
fn the_command_runs_docker_never_the_binary_on_the_host() {
    let c = cmd();
    assert_eq!(c[0], "docker");
    assert!(c.contains(&"run".to_string()));
    assert!(c.iter().any(|a| a == "factory-toolchain:1"));
    assert!(c.iter().any(|a| a.contains("/work/bin/solution")));
    assert!(c.iter().any(|a| a.contains("/work/case01")));
}

#[test]
fn the_command_has_no_network() {
    let c = cmd();
    assert!(has_pair(&c, "--network", "none") || has_pair(&c, "--net", "none"), "{c:?}");
}

#[test]
fn the_command_has_an_empty_environment() {
    let c = cmd();
    for a in &c {
        assert!(
            a != "-e"
                && a != "--env"
                && a != "--env-file"
                && !a.starts_with("--env=")
                && !a.starts_with("--env-file="),
            "environment passed: {c:?}"
        );
    }
}

#[test]
fn the_command_sets_a_memory_limit() {
    let c = cmd();
    let value = c
        .windows(2)
        .find(|w| w[0] == "--memory" || w[0] == "-m")
        .map(|w| w[1].clone())
        .or_else(|| c.iter().find_map(|a| a.strip_prefix("--memory=").map(String::from)))
        .unwrap_or_else(|| panic!("no memory limit: {c:?}"));
    let v = value.to_lowercase();
    assert!(
        ["512m", "512mb", "536870912"].contains(&v.as_str()),
        "memory limit {value:?} is not 512 MiB"
    );
}

#[test]
fn the_command_is_not_privileged_and_mounts_no_docker_socket() {
    let c = cmd();
    assert!(!c.iter().any(|a| a == "--privileged"));
    assert!(!c.iter().any(|a| a.contains("docker.sock")));
    assert!(!c.iter().any(|a| a.contains("--cap-add")));
}

#[test]
fn the_command_names_the_container_so_it_can_be_stopped() {
    let c = cmd();
    assert!(has_pair(&c, "--name", "acc-run-7"), "{c:?}");
}

#[test]
fn the_stop_command_stops_the_named_container() {
    let s = container_stop_command("acc-run-7");
    assert_eq!(s[0], "docker");
    assert!(s.iter().any(|a| a == "kill" || a == "stop" || a == "rm"), "{s:?}");
    assert!(s.iter().any(|a| a == "acc-run-7"), "{s:?}");
}

#[test]
fn the_limits_change_with_the_arguments() {
    let c = container_command(
        "img",
        "n",
        Path::new("/b"),
        Path::new("/c"),
        64,
        Duration::from_secs(3),
    );
    let joined = c.join(" ").to_lowercase();
    assert!(joined.contains("64m") || joined.contains("67108864"), "{joined}");
    assert!(!joined.contains("512m"));
}
