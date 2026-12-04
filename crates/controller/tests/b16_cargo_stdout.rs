//! Acceptance tests for B-16: the controller records cargo's standard output, where a failing
//! test's message goes, beside its errors in the run record (docs/plan.md#controller, "a failing
//! test's message kept in the run record"). Standard library plus the `controller` crate.
//!
//! The spec names no Rust items, so these tests fix one public function of the `controller`
//! crate, which the controller's binary calls for every cargo run it makes in the toolchain
//! container:
//!
//! * `controller::append_cargo_output(log: &Path, stdout: &[u8], stderr: &[u8])
//!   -> Result<(), controller::Error>` appends both streams of one cargo run to the run's log
//!   file, creating it when missing. Before B-16 only standard error reached the log, so a
//!   failing test's `assertion failed` message, which `cargo test` prints on standard output,
//!   was lost. Both streams are kept byte for byte (lossless, no UTF-8 requirement), earlier
//!   content is never overwritten, and a later call lands after an earlier one.

use std::fs;
use std::path::PathBuf;

use controller::append_cargo_output;

fn temp_log(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("b16-{}-{name}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir.join("cargo.log")
}

fn contains(hay: &[u8], needle: &[u8]) -> bool {
    needle.is_empty() || hay.windows(needle.len()).any(|w| w == needle)
}

fn find(hay: &[u8], needle: &[u8]) -> Option<usize> {
    hay.windows(needle.len()).position(|w| w == needle)
}

const STDOUT: &str = "running 1 test\ntest parses_the_row ... FAILED\n\nfailures:\n\n---- parses_the_row stdout ----\nthread 'parses_the_row' panicked at tests/a.rs:7:5:\nassertion `left == right` failed: wrong row\n  left: 3\n right: 4\n";
const STDERR: &str = "error[E0425]: cannot find value `x` in this scope\n";

#[test]
fn a_failing_tests_message_on_stdout_is_recorded() {
    let log = temp_log("stdout");
    append_cargo_output(&log, STDOUT.as_bytes(), b"").unwrap();
    let text = fs::read_to_string(&log).unwrap();
    assert!(text.contains("assertion `left == right` failed: wrong row"), "{text}");
    assert!(text.contains("left: 3") && text.contains("right: 4"), "{text}");
}

#[test]
fn errors_on_stderr_are_still_recorded() {
    let log = temp_log("stderr");
    append_cargo_output(&log, b"", STDERR.as_bytes()).unwrap();
    let text = fs::read_to_string(&log).unwrap();
    assert!(text.contains("error[E0425]: cannot find value `x` in this scope"), "{text}");
}

#[test]
fn both_streams_of_one_run_are_recorded_whole() {
    let log = temp_log("both");
    append_cargo_output(&log, STDOUT.as_bytes(), STDERR.as_bytes()).unwrap();
    let bytes = fs::read(&log).unwrap();
    assert!(contains(&bytes, STDOUT.as_bytes()), "stdout is not whole in the log");
    assert!(contains(&bytes, STDERR.as_bytes()), "stderr is not whole in the log");
}

#[test]
fn a_second_run_is_appended_after_the_first() {
    let log = temp_log("append");
    append_cargo_output(&log, b"first-out\n", b"first-err\n").unwrap();
    append_cargo_output(&log, b"second-out\n", b"second-err\n").unwrap();
    let bytes = fs::read(&log).unwrap();
    let last_of_first = ["first-out", "first-err"].iter().map(|s| find(&bytes, s.as_bytes()).expect(s)).max().unwrap();
    let first_of_second = ["second-out", "second-err"].iter().map(|s| find(&bytes, s.as_bytes()).expect(s)).min().unwrap();
    assert!(last_of_first < first_of_second);
}

#[test]
fn existing_log_content_is_kept() {
    let log = temp_log("keep");
    fs::write(&log, "earlier line\n").unwrap();
    append_cargo_output(&log, b"out\n", b"err\n").unwrap();
    let text = fs::read_to_string(&log).unwrap();
    assert!(text.starts_with("earlier line\n"), "{text}");
    assert!(text.contains("out") && text.contains("err"), "{text}");
}

#[test]
fn bytes_that_are_not_utf8_are_kept_and_do_not_fail_the_record() {
    let log = temp_log("bytes");
    let out: &[u8] = b"msg \xff\xfe end\n";
    append_cargo_output(&log, out, b"e\n").unwrap();
    assert!(contains(&fs::read(&log).unwrap(), out));
}

#[test]
fn a_log_in_a_missing_directory_is_an_error_not_a_panic() {
    let log = temp_log("missing").parent().unwrap().join("no/such/dir/cargo.log");
    assert!(append_cargo_output(&log, b"out", b"err").is_err());
}
