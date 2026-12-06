//! The gate's state directory: the `STOP` file, the ledger and the record.
//!
//! The ledger is an append-only text file, one fact per line, so a retried or
//! duplicated job reads what earlier runs did:
//!
//! - `accepted <day> <part> <commit> <answer>`: AoC accepted the part with
//!   that answer; it is never submitted again, and a rerun or a later result
//!   on the part is answered from it;
//! - `rerun-accepted <issue> <commit>`, `rerun-done <issue> <step>`: a rerun's
//!   progress after it is accepted;
//! - `wrong <day> <part>`: one wrong submission on the part;
//! - `wait-until <unix seconds>`: AoC asked the client to wait until then;
//! - `merged <issue>`: the build issue's branch was merged.

use std::fs::{self, OpenOptions};
use std::io::Write;
use std::time::{SystemTime, UNIX_EPOCH};

use crate::{Error, Gate};

pub const STOP_FILE: &str = "STOP";
pub const LEDGER_FILE: &str = "ledger.txt";
pub const RECORD_FILE: &str = "gate.jsonl";

impl Gate {
    pub(crate) fn stopped(&self) -> bool {
        poller::stop_requested(&self.state_dir)
    }

    /// Creates `STOP` with the reason, which holds no puzzle text.
    pub(crate) fn stop_line(&self, reason: &str) -> Result<(), Error> {
        fs::create_dir_all(&self.state_dir).map_err(state)?;
        fs::write(self.state_dir.join(STOP_FILE), format!("{reason}\n")).map_err(state)
    }

    fn ledger(&self) -> Vec<Vec<String>> {
        fs::read_to_string(self.state_dir.join(LEDGER_FILE))
            .unwrap_or_default()
            .lines()
            .map(|l| l.split_whitespace().map(str::to_string).collect())
            .collect()
    }

    pub(crate) fn ledger_has(&self, fact: &[&str]) -> bool {
        self.ledger().iter().any(|l| l.iter().map(String::as_str).eq(fact.iter().copied()))
    }

    /// The first ledger line that starts with `prefix`.
    pub(crate) fn ledger_find(&self, prefix: &[&str]) -> Option<Vec<String>> {
        self.ledger()
            .into_iter()
            .find(|l| l.len() >= prefix.len() && l.iter().zip(prefix).all(|(a, b)| a == b))
    }

    pub(crate) fn note(&self, fact: &[&str]) -> Result<(), Error> {
        append(&self.state_dir, LEDGER_FILE, &fact.join(" "))
    }

    /// The wrong submissions the gate has made on one part.
    pub fn wrong_submissions(&self, day: u8, part: u8) -> u32 {
        let (d, p) = (day.to_string(), part.to_string());
        self.ledger_has_count(&["wrong", &d, &p])
    }

    fn ledger_has_count(&self, fact: &[&str]) -> u32 {
        let n = self
            .ledger()
            .iter()
            .filter(|l| l.iter().map(String::as_str).eq(fact.iter().copied()))
            .count();
        u32::try_from(n).unwrap_or(u32::MAX)
    }

    /// The latest time AoC asked the gate to wait until, in Unix seconds.
    pub(crate) fn wait_until(&self) -> Option<u64> {
        self.ledger()
            .iter()
            .filter(|l| l.len() == 2 && l[0] == "wait-until")
            .filter_map(|l| l[1].parse().ok())
            .max()
    }

    /// Appends one row to `gate.jsonl`.
    pub(crate) fn record(&self, mut row: serde_json::Value) -> Result<(), Error> {
        if let Some(o) = row.as_object_mut() {
            o.insert("at".into(), now().into());
        }
        append(&self.state_dir, RECORD_FILE, &row.to_string())
    }

    /// Keeps AoC's full response page beside the record, never in a comment.
    pub(crate) fn keep_page(&self, day: u8, part: u8, page: &str) -> Result<String, Error> {
        let dir = self.state_dir.join("responses");
        fs::create_dir_all(&dir).map_err(state)?;
        let name = format!("day-{day:02}-part-{part}-{}.html", now_nanos());
        fs::write(dir.join(&name), page).map_err(state)?;
        Ok(format!("responses/{name}"))
    }
}

fn append(dir: &std::path::Path, file: &str, line: &str) -> Result<(), Error> {
    fs::create_dir_all(dir).map_err(state)?;
    let mut f = OpenOptions::new().create(true).append(true).open(dir.join(file)).map_err(state)?;
    writeln!(f, "{line}").map_err(state)
}

fn state(e: std::io::Error) -> Error {
    Error::State(e.to_string())
}

pub(crate) fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

fn now_nanos() -> u128 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_nanos())
}

impl Gate {
    /// The answer AoC accepted for one part, as the ledger records it.
    /// `None` when the part is not accepted, or when its ledger line predates
    /// the answer being kept beside the commit.
    pub fn accepted_answer(&self, day: u8, part: u8) -> Option<String> {
        let (d, p) = (day.to_string(), part.to_string());
        self.ledger_find(&["accepted", &d, &p]).and_then(|l| l.get(4).cloned())
    }
}
