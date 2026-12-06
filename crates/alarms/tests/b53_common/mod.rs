//! The fixture and the contract shared by the B-53 acceptance tests of the `alarms` helper
//! (docs/plan.md#control-tower). The spec names no interface, so these tests fix one.
//!
//! The program: the binary `alarms` of the crate `alarms` (`crates/alarms`), run with no arguments.
//! One run is one evaluation of every rule. It is driven as a program, with fakes first on `PATH`.
//!
//! Environment the tests set:
//!
//! * `HOME`: a temp directory. The helper reads `$HOME/.config/agent-factory/env` (lines
//!   `NAME=value`, no quoting, holding `PROMETHEUS_URL` and `FACTORY_SLACK_CHANNEL`), keeps its
//!   state in `$HOME/af/state/alarms.json`, appends its log to `$HOME/af/logs/alarms.log`, reads
//!   hasami's stop file `$HOME/af/STOP`, and writes `af_alarm_active` into the metrics file
//!   `$HOME/af/status/metrics`, as the gate's status writer does for hasami.
//! * `AF_ALARMS_CONFIG`: the path of the rules' TOML file (the shipped one is `config/alarms.toml`).
//!   Its schema is fixed by [`DEFAULT_CONFIG`] below, and the shipped file uses the same.
//! * `AF_ALARMS_NOW`: the time of the run, in seconds since the epoch. The helper takes no other
//!   clock for repeats, for the projection or for the age of hasami's `STOP`.
//!
//! The fake `curl` (a bash script on `PATH`) takes the query from `--data-urlencode query=...` or
//! from a `query=` in the URL (percent-decoded), appends it to `curl.log`, and answers from
//! `answers.tsv`: the line whose first column is the query exactly gives the response, either a
//! Prometheus instant-query JSON or the word `FAIL`, which makes curl exit 22 with no output. A
//! query with no line gets an empty vector. So the helper must send exactly these queries:
//!
//! | what it reads                         | query                                               | labels read          |
//! | ------------------------------------- | --------------------------------------------------- | -------------------- |
//! | each key's spend                      | `af_key_spend_usd`                                  | `key`                |
//! | each key's budget                     | `af_key_budget_usd`                                 | `key`                |
//! | spend 15 minutes ago                  | `af_key_spend_usd offset 15m`                       | `key`                |
//! | spend 24 hours ago                    | `af_key_spend_usd offset 24h`                       | `key`                |
//! | the seats running                     | `af_run_active`                                     | `rig`                |
//! | how long each running seat has run    | `af_live_seconds`                                   | `rig`                |
//! | each rig's wall time quantiles        | `af_rig_wall_seconds`                               | `rig`, `quantile`    |
//! | a backend waiting for 15 minutes      | `min_over_time(af_backend_waiting[15m])`            | `backend`            |
//! | the line stopped on dev for 10 minutes| `min_over_time(af_line_stopped{host="dev"}[10m])`   |                      |
//! | each part's highest state in 2 hours  | `max_over_time(af_item_code{kind="part"}[2h])`      | `item`               |
//! | the parts that existed 2 hours ago    | `af_item_code{kind="part"} offset 2h`               | `item`               |
//!
//! A seat of a key is a run whose `af_run_active` `rig` label equals the key's name (`validator`,
//! `explainer`, or a rig's name). A part has no result at the gate while its highest code in the
//! last 2 hours is below 7 (`accepted`), and it counts only if it also existed 2 hours ago. The
//! fake `openclaw` writes each call's arguments, one per line, to `msgs/NNNN.args`; the helper must
//! call it as `openclaw message send --channel slack --target $FACTORY_SLACK_CHANNEL -m TEXT`.
//!
//! Alarm ids, priorities and responses (a message's text starts with the priority in brackets,
//! then the alarm id and the subject):
//!
//! | id                | priority | subject  | the raise message holds                         |
//! | ----------------- | -------- | -------- | ----------------------------------------------- |
//! | `budget-warning`  | low      | key      | `top up the key`                                |
//! | `budget-critical` | high     | key      | `top up the key`                                |
//! | `budget-spent`    | high     | key      | `top up the key`                                |
//! | `projection`      | low      | key      |                                                 |
//! | `outside-purpose` | high     | key      | `find what is using the key`                    |
//! | `slow-run`        | low      | rig      |                                                 |
//! | `backend-waiting` | low      | backend  |                                                 |
//! | `line-stopped`    | high     | `dev` or `hasami` | `read the reason`                      |
//! | `no-answer`       | high     | item     |                                                 |
//! | `blind`           | high     | `prometheus` | `alarms blind`                              |
//!
//! Every raise message also holds `Response:` and the priority in capitals in brackets, `[LOW]` or
//! `[HIGH]`. A clear message holds `cleared`, the id and the subject, and no raise message holds
//! `cleared`.

#![allow(dead_code)]

use std::collections::BTreeMap;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::process::{Command, Output};
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, SystemTime};

/// 2026-12-06T12:00:00Z.
pub const T0: u64 = 1_796_558_400;
pub const MIN: u64 = 60;
pub const HOUR: u64 = 3600;

pub const CHANNEL: &str = "C0FACTORY";

pub const SPEND: &str = "af_key_spend_usd";
pub const BUDGET: &str = "af_key_budget_usd";
pub const SPEND_15M: &str = "af_key_spend_usd offset 15m";
pub const SPEND_24H: &str = "af_key_spend_usd offset 24h";
pub const RUN: &str = "af_run_active";
pub const LIVE: &str = "af_live_seconds";
pub const WALL: &str = "af_rig_wall_seconds";
pub const WAITING: &str = "min_over_time(af_backend_waiting[15m])";
pub const STOPPED: &str = "min_over_time(af_line_stopped{host=\"dev\"}[10m])";
pub const CODE_MAX: &str = "max_over_time(af_item_code{kind=\"part\"}[2h])";
pub const CODE_2H: &str = "af_item_code{kind=\"part\"} offset 2h";

pub const ALL_QUERIES: [&str; 11] =
    [SPEND, BUDGET, SPEND_15M, SPEND_24H, RUN, LIVE, WALL, WAITING, STOPPED, CODE_MAX, CODE_2H];

/// The shipped config's schema, with the shipped thresholds.
pub const DEFAULT_CONFIG: &str = "\
[budget]
warning = 0.5
critical = 0.8

[projection]
until = \"2026-12-25\"

[outside_purpose]
usd = 0.5

[slow_run]
factor = 2.0

[repeat]
high_hours = 12
";

static N: AtomicU32 = AtomicU32::new(0);

const FAKE_CURL: &str = r##"#!/usr/bin/env bash
F=__F__
q=""
for a in "$@"; do
  case "$a" in
    query=*) q="${a#query=}" ;;
    *query=*)
      rest="${a#*query=}"; rest="${rest%%&*}"; rest="${rest//+/ }"
      q=$(printf '%b' "${rest//%/\\x}") ;;
  esac
done
printf '%s\n' "$q" >> "$F/curl.log"
ans=$(Q="$q" awk -F'\t' '$1 == ENVIRON["Q"] { print $2; exit }' "$F/answers.tsv" 2>/dev/null)
if [ "$ans" = FAIL ]; then exit 22; fi
if [ -z "$ans" ]; then ans='{"status":"success","data":{"resultType":"vector","result":[]}}'; fi
printf '%s' "$ans"
"##;

const FAKE_OPENCLAW: &str = r##"#!/usr/bin/env bash
F=__F__
mkdir -p "$F/msgs"
n=$(ls "$F/msgs" | wc -l)
printf '%s\n' "$@" > "$F/msgs/$(printf %04d "$n").args"
"##;

pub struct World {
    pub root: PathBuf,
    pub home: PathBuf,
    pub fake: PathBuf,
    pub config: PathBuf,
    answers: BTreeMap<String, String>,
}

/// One instant-vector result: labels and a value.
pub fn vector(rows: &[(&[(&str, &str)], &str)]) -> String {
    let rows: Vec<String> = rows
        .iter()
        .map(|(labels, v)| {
            let l: Vec<String> = labels.iter().map(|(k, x)| format!("\"{k}\":\"{x}\"")).collect();
            format!("{{\"metric\":{{{}}},\"value\":[1796558400,\"{v}\"]}}", l.join(","))
        })
        .collect();
    format!("{{\"status\":\"success\",\"data\":{{\"resultType\":\"vector\",\"result\":[{}]}}}}", rows.join(","))
}

impl World {
    pub fn new() -> World {
        let root = std::env::temp_dir().join(format!("b53a-{}-{}", std::process::id(), N.fetch_add(1, Ordering::SeqCst)));
        let _ = fs::remove_dir_all(&root);
        let home = root.join("home");
        let fake = root.join("fake");
        fs::create_dir_all(home.join(".config/agent-factory")).unwrap();
        fs::create_dir_all(fake.join("bin")).unwrap();
        fs::write(
            home.join(".config/agent-factory/env"),
            format!("PROMETHEUS_URL=http://prom.test:9090\nFACTORY_SLACK_CHANNEL={CHANNEL}\n"),
        )
        .unwrap();
        for (name, body) in [("curl", FAKE_CURL), ("openclaw", FAKE_OPENCLAW)] {
            let p = fake.join("bin").join(name);
            fs::write(&p, body.replace("__F__", fake.to_str().unwrap())).unwrap();
            fs::set_permissions(&p, fs::Permissions::from_mode(0o755)).unwrap();
        }
        let config = root.join("alarms.toml");
        fs::write(&config, DEFAULT_CONFIG).unwrap();
        let mut w = World { root, home, fake, config, answers: BTreeMap::new() };
        w.write_answers();
        w
    }

    /// Edits the config: `from` is replaced by `to`, and earlier edits stay.
    pub fn config_with(&self, from: &str, to: &str) {
        let now = fs::read_to_string(&self.config).unwrap();
        assert!(now.contains(from), "{from} is not in the config");
        fs::write(&self.config, now.replace(from, to)).unwrap();
    }

    pub fn answer(&mut self, query: &str, json: String) {
        self.answers.insert(query.to_string(), json);
        self.write_answers();
    }

    pub fn fail(&mut self, query: &str) {
        self.answers.insert(query.to_string(), "FAIL".to_string());
        self.write_answers();
    }

    pub fn fail_all(&mut self) {
        for q in ALL_QUERIES {
            self.fail(q);
        }
    }

    pub fn clear_answers(&mut self) {
        self.answers.clear();
        self.write_answers();
    }

    fn write_answers(&mut self) {
        let text: String = self.answers.iter().map(|(q, a)| format!("{q}\t{a}\n")).collect();
        fs::write(self.fake.join("answers.tsv"), text).unwrap();
    }

    /// One key at a given spend and budget, with its spend 15 minutes and 24 hours ago.
    pub fn key(&mut self, key: &str, spend: &str, budget: &str) {
        self.answer(SPEND, vector(&[(&[("key", key)], spend)]));
        self.answer(BUDGET, vector(&[(&[("key", key)], budget)]));
        self.answer(SPEND_15M, vector(&[(&[("key", key)], spend)]));
        self.answer(SPEND_24H, vector(&[(&[("key", key)], spend)]));
    }

    /// Writes hasami's `STOP`, last changed `age` seconds before `now`.
    pub fn stop_file(&self, now: u64, age: u64) {
        fs::create_dir_all(self.home.join("af")).unwrap();
        let p = self.home.join("af/STOP");
        fs::write(&p, "by hand\n").unwrap();
        let f = fs::OpenOptions::new().write(true).open(&p).unwrap();
        f.set_modified(SystemTime::UNIX_EPOCH + Duration::from_secs(now - age)).unwrap();
    }

    pub fn run_any(&self, now: u64) -> Output {
        let path = format!("{}:/usr/bin:/bin", self.fake.join("bin").display());
        Command::new(env!("CARGO_BIN_EXE_alarms"))
            .env_clear()
            .env("PATH", path)
            .env("HOME", &self.home)
            .env("AF_ALARMS_CONFIG", &self.config)
            .env("AF_ALARMS_NOW", now.to_string())
            .output()
            .expect("the alarms binary runs")
    }

    /// A run that must exit 0.
    pub fn run(&self, now: u64) {
        let o = self.run_any(now);
        assert!(
            o.status.success(),
            "alarms failed: {:?}\n{}\n{}",
            o.status,
            String::from_utf8_lossy(&o.stdout),
            String::from_utf8_lossy(&o.stderr)
        );
    }

    /// The posted messages in order, each the text after `-m`; the call's other arguments are
    /// checked to be `message send --channel slack --target C0FACTORY -m`.
    pub fn messages(&self) -> Vec<String> {
        let dir = self.fake.join("msgs");
        let mut files: Vec<PathBuf> = fs::read_dir(&dir).map(|d| d.map(|e| e.unwrap().path()).collect()).unwrap_or_default();
        files.sort();
        files
            .iter()
            .map(|f| {
                let text = fs::read_to_string(f).unwrap();
                let args: Vec<&str> = text.strip_suffix('\n').unwrap_or(&text).splitn(8, '\n').collect();
                assert_eq!(args[..7], ["message", "send", "--channel", "slack", "--target", CHANNEL, "-m"], "{text}");
                args[7].to_string()
            })
            .collect()
    }

    /// The posted messages that name `id`.
    pub fn about(&self, id: &str) -> Vec<String> {
        self.messages().into_iter().filter(|m| m.contains(id)).collect()
    }

    /// The queries sent, in order.
    pub fn queries(&self) -> Vec<String> {
        fs::read_to_string(self.fake.join("curl.log")).unwrap_or_default().lines().map(String::from).collect()
    }

    pub fn state_file(&self) -> PathBuf {
        self.home.join("af/state/alarms.json")
    }

    pub fn metrics(&self) -> String {
        fs::read_to_string(self.home.join("af/status/metrics")).unwrap_or_default()
    }

    pub fn log(&self) -> String {
        fs::read_to_string(self.home.join("af/logs/alarms.log")).unwrap_or_default()
    }
}

/// A message that raises: it holds the id, the subject, the priority in brackets, `Response:`.
pub fn assert_raise(m: &str, id: &str, subject: &str, priority: &str, response: Option<&str>) {
    assert!(m.contains(id), "{m}");
    assert!(m.contains(subject), "{m}");
    assert!(m.contains(&format!("[{priority}]")), "{m}");
    assert!(m.contains("Response:"), "{m}");
    assert!(!m.contains("cleared"), "{m}");
    if let Some(r) = response {
        assert!(m.contains(r), "{m}");
    }
}

pub fn assert_clear(m: &str, id: &str, subject: &str) {
    assert!(m.contains("cleared"), "{m}");
    assert!(m.contains(id), "{m}");
    assert!(m.contains(subject), "{m}");
}
