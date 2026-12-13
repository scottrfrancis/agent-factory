//! The log of publications that failed (B-99, docs/plan.md#publish). The
//! helper's callers discard standard error, so each run that prints `failed`
//! or `leak` also appends its reason, as standard error shows it, to
//! [`LOG_PATH`] under `AF_HOME`. A run that prints any other word writes
//! nothing there.

use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::Path;

use factory_core::floor::floor_time;

use crate::Request;

/// The log, under `AF_HOME`.
pub const LOG_PATH: &str = "logs/aoc-publish.log";

/// One line of the log: `<time> <word> <request> <message>`, the time
/// `unix_seconds` as RFC 3339 in UTC to the second, and the message with
/// each line break in it replaced by a space. It ends in a newline.
pub fn log_line(unix_seconds: u64, word: &str, request: Request, message: &str) -> String {
    let time = format!("{}:{:02}Z", floor_time(unix_seconds).replacen(' ', "T", 1), unix_seconds % 60);
    let message = message.replace("\r\n", " ").replace(['\r', '\n'], " ");
    format!("{time} {word} {request} {message}\n")
}

/// Appends `line` to [`LOG_PATH`] under `af`, creating the directory and the
/// file when they are missing. The file is never truncated.
pub fn append_log(af: &Path, line: &str) -> std::io::Result<()> {
    let path = af.join(LOG_PATH);
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    OpenOptions::new().create(true).append(true).open(path)?.write_all(line.as_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::day_over_at;

    #[test]
    fn a_line_holds_the_utc_time_to_the_second_the_word_the_request_and_the_message() {
        let t = u64::try_from(day_over_at(1)).unwrap();
        assert_eq!(
            log_line(t, "failed", Request::Backfill(12), "cache: no cached input in /x"),
            "2026-12-02T05:00:00Z failed backfill 12 cache: no cached input in /x\n"
        );
        assert_eq!(log_line(t + 3_599, "leak", Request::Nightly, "m"), "2026-12-02T05:59:59Z leak nightly m\n");
        assert_eq!(log_line(0, "failed", Request::Nightly, "m"), "1970-01-01T00:00:00Z failed nightly m\n");
    }

    #[test]
    fn each_line_break_in_the_message_is_a_space() {
        let line = log_line(0, "failed", Request::Backfill(5), "one\ntwo\r\nthree\rfour");
        assert_eq!(line, "1970-01-01T00:00:00Z failed backfill 05 one two three four\n");
    }

    #[test]
    fn the_log_and_its_directory_are_created_and_lines_appended() {
        let af = std::env::temp_dir().join(format!("b99-failure-log-{}", std::process::id()));
        let _ = fs::remove_dir_all(&af);
        append_log(&af, "first\n").unwrap();
        append_log(&af, "second\n").unwrap();
        assert_eq!(fs::read_to_string(af.join(LOG_PATH)).unwrap(), "first\nsecond\n");
        fs::remove_dir_all(af.join("logs")).unwrap();
        fs::write(af.join("logs"), "a file\n").unwrap();
        assert!(append_log(&af, "third\n").is_err());
        assert_eq!(fs::read_to_string(af.join("logs")).unwrap(), "a file\n");
    }
}
