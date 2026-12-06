//! The Control Tower's floor (docs/plan.md#control-tower): the stations, each with a state code
//! and a label built only from its fixed template, the model backends and the label builders.
//!
//! A label is checked against its station's templates, each hole of which holds a value of one
//! of this crate's patterns, so no free text reaches the floor. A label whose value fails its
//! pattern is replaced by the station's name alone.

use crate::activity;
use crate::status::{JOB_OUTCOMES, is_id, is_item, is_verdict_word};
use crate::thread::is_rig_name;

/// The model backends: the Anthropic API through the proxy, oMLX on Studio, vLLM on dev-ai and
/// dev-ai's Ollama, which serves Ollama's cloud models.
pub const BACKENDS: &[&str] = &["anthropic", "studio-omlx", "devai-vllm", "devai-ollama"];

/// The floor's fixed stations. Each rig and each backend is a station too, by its name.
/// `bladerunner` is BladeRunner14, the laptop that runs line G's rig and its model
/// (docs/plan.md#line-g-on-bladerunner14).
pub const STATIONS: &[&str] = &[
    "aoc_in", "intake", "thread", "controller", "validator", "check", "result", "proxy", "gate", "submit", "aoc_out",
    "bladerunner",
];

/// The laptop's words on the floor: it answered, it did not, or its own model service holds
/// its GPU.
pub const HOST_STATES: &[&str] = &["up", "down", "gpu busy"];

/// A station's state codes: 0 idle, 1 working, 2 waiting, 3 failed, 4 stopped.
pub const STATION_STATES: &[&str] = &["idle", "working", "waiting", "failed", "stopped"];

/// The longest label the floor holds.
const MAX_LABEL: usize = 200;

/// The backend a model runs on: `claude-*` models on `anthropic`, `coder` on `studio-omlx` and
/// `workhorse` on `devai-vllm`, and Ollama's cloud models `kimi-k3` and `glm-5.4` on `devai-ollama`.
pub fn backend_for_model(model: &str) -> Option<&'static str> {
    match model {
        "coder" => Some("studio-omlx"),
        "workhorse" => Some("devai-vllm"),
        "kimi-k3" | "glm-5.4" => Some("devai-ollama"),
        m if m.strip_prefix("claude-").is_some_and(|rest| !rest.is_empty()) && is_id(m) => Some("anthropic"),
        _ => None,
    }
}

/// How many runs, each `(model, activity word)`, wait on `backend`: those whose activity is
/// `model` and whose model runs there.
pub fn backend_waiting(runs: &[(&str, &str)], backend: &str) -> u64 {
    runs.iter().filter(|(m, a)| *a == "model" && backend_for_model(m) == Some(backend)).count() as u64
}

/// Is `s` a station of the floor: a fixed station, a backend or a rig's name?
pub fn is_station(s: &str) -> bool {
    STATIONS.contains(&s) || BACKENDS.contains(&s) || is_rig_name(s)
}

/// Is `s` a line of the floor that carries tokens per minute: a rig's or a backend's?
pub fn is_line(s: &str) -> bool {
    BACKENDS.contains(&s) || is_rig_name(s)
}

/// A station's templates, holes in braces, the first one's head being the station's name.
fn templates(station: &str) -> Vec<String> {
    let fixed: &[&str] = match station {
        "aoc_in" => &["AoC 2026 · day {day} unlocked {time}"],
        "intake" => &["Intake · hasami · last run {time}, {outcome}"],
        "thread" => &["Issue thread · {count} open"],
        "controller" => &[
            "Controller · dev · idle",
            "Controller · dev · {item}",
            "Controller · dev · {item}, rerun {count}",
            "Controller · dev · idle · as of {hhmm}",
            "Controller · dev · {item} · as of {hhmm}",
            "Controller · dev · {item}, rerun {count} · as of {hhmm}",
        ],
        "validator" => &["Validator · {activity}", "Validator · {activity} · {count} tests", "Validator · budget-out"],
        "check" => &[
            "Suite check · last: {rig} passed {count} of {count}",
            "Suite check · last: {rig} failed",
            "Suite check · last: failed",
        ],
        "result" => &["Result comment · {count} pending"],
        "proxy" => &["LiteLLM proxy · {count} runs · ${money} of ${money}"],
        "gate" => &["Gate · hasami · {activity}", "Gate · hasami · {activity} · {item}"],
        "submit" => &["Submit · last: {verdict}, {time}"],
        "aoc_out" => &["AoC verdicts · {count} stars"],
        "anthropic" => &["anthropic · {count} waiting"],
        "studio-omlx" => &["studio-omlx · {updown} · {count} waiting"],
        "devai-vllm" => &[
            "devai-vllm · {updown} · {count} waiting",
            "devai-vllm · {updown} · {count} waiting · {count} running · {count} queued · cache {percent}%",
        ],
        "devai-ollama" => &["devai-ollama · up · {count} waiting", "devai-ollama · down"],
        "bladerunner" => &["BladeRunner14 · up", "BladeRunner14 · down", "BladeRunner14 · gpu busy"],
        _ => &[],
    };
    if !fixed.is_empty() {
        return fixed.iter().map(|t| t.to_string()).collect();
    }
    if is_rig_name(station) {
        let head = format!("{station} · {{harness}} · {{model}} · {{activity}}");
        let run = format!("{head} · {{count}} turns · {{count}}k tok · {{count}} min");
        let budget_out = format!("{station} · {{harness}} · {{model}} · budget-out");
        return vec![head, run, budget_out];
    }
    Vec::new()
}

/// The station's name as the floor shows it alone, such as `Controller` or `rig-a`.
pub fn station_name(station: &str) -> Option<String> {
    let t = templates(station);
    let first = t.first()?;
    Some(first.split(" · ").next().unwrap_or(first).to_string())
}

/// Is `label` one of `station`'s templates with every hole's value passing its pattern, or the
/// station's name alone?
pub fn is_station_label(station: &str, label: &str) -> bool {
    if label.len() > MAX_LABEL || label.is_empty() {
        return false;
    }
    if station_name(station).as_deref() == Some(label) {
        return true;
    }
    templates(station).iter().any(|t| matches(&tokens(t), label))
}

/// `label` if it fits `station`'s templates, else the station's name alone.
fn checked(station: &str, label: String) -> String {
    if is_station_label(station, &label) { label } else { station_name(station).unwrap_or_default() }
}

/// The controller's label: `Controller · dev · {item}`, with `, rerun {n}` after a wrong answer,
/// or `Controller · dev · idle`.
pub fn floor_label_controller(item: Option<&str>, rerun: u32) -> String {
    let label = match item {
        None => "Controller · dev · idle".to_string(),
        Some(i) if rerun > 0 => format!("Controller · dev · {i}, rerun {rerun}"),
        Some(i) => format!("Controller · dev · {i}"),
    };
    checked("controller", label)
}

/// The controller's label as [`floor_label_controller`] builds it, ending with ` · as of HH:MM`,
/// the time `now` (Unix seconds) in Pacific time, so a panel shows how old the floor is.
pub fn floor_label_controller_at(item: Option<&str>, rerun: u32, now: u64) -> String {
    checked("controller", format!("{} · as of {}", floor_label_controller(item, rerun), pacific_hhmm(now)))
}

/// A rig's label: `{rig} · {harness} · {model} · {activity}`, with
/// ` · {turns} turns · {tokens}k tok · {minutes} min` during a run, `run` being
/// `(turns, tokens, minutes)`.
pub fn floor_label_rig(rig: &str, harness: &str, model: &str, activity: &str, run: Option<(u64, u64, u64)>) -> String {
    if !is_rig_name(rig) || STATIONS.contains(&rig) || BACKENDS.contains(&rig) {
        return String::new();
    }
    let mut label = format!("{rig} · {harness} · {model} · {activity}");
    if let Some((turns, tokens, minutes)) = run {
        label.push_str(&format!(" · {turns} turns · {}k tok · {minutes} min", tokens / 1000));
    }
    checked(rig, label)
}

/// The label of a rig whose proxy key is spent (B-41): `{rig} · {harness} · {model} · budget-out`.
/// The floor shows the station stopped.
pub fn floor_label_rig_budget_out(rig: &str, harness: &str, model: &str) -> String {
    if !is_rig_name(rig) || STATIONS.contains(&rig) || BACKENDS.contains(&rig) {
        return String::new();
    }
    checked(rig, format!("{rig} · {harness} · {model} · budget-out"))
}

/// The validator's label when its proxy key is spent: `Validator · budget-out`.
pub fn floor_label_validator_budget_out() -> String {
    checked("validator", "Validator · budget-out".to_string())
}

/// A backend's label: `{backend} · {up or down} · {count} waiting`, without `up or down` for
/// `anthropic`, with no count for `devai-ollama` when it is down, and for `devai-vllm` with ` · {running} running · {queued} queued · cache
/// {percent}%` when vLLM's page gave them, `vllm` being `(running, queued, cache fraction)`.
pub fn floor_label_backend(backend: &str, up: Option<bool>, waiting: u64, vllm: Option<(u64, u64, f64)>) -> String {
    if !BACKENDS.contains(&backend) {
        return String::new();
    }
    let mut label = backend.to_string();
    if backend != "anthropic" {
        match up {
            Some(true) => label.push_str(" · up"),
            Some(false) if backend == "devai-ollama" => return checked(backend, format!("{backend} · down")),
            Some(false) => label.push_str(" · down"),
            None => return backend.to_string(),
        }
    }
    label.push_str(&format!(" · {waiting} waiting"));
    if let (Some((running, queued, cache)), "devai-vllm") = (vllm, backend) {
        if cache.is_finite() {
            let percent = (cache * 100.0).round().clamp(0.0, 100.0) as u64;
            label.push_str(&format!(" · {running} running · {queued} queued · cache {percent}%"));
        }
    }
    checked(backend, label)
}

/// BladeRunner14's label: `BladeRunner14 · up`, `· down` or `· gpu busy`, `state` being one of
/// [`HOST_STATES`]; any other word gives the station's name alone.
pub fn floor_label_bladerunner(state: &str) -> String {
    checked("bladerunner", format!("BladeRunner14 · {state}"))
}

/// The gate's label: `Gate · hasami · {activity}`, with ` · {item}`.
pub fn floor_label_gate(activity: &str, item: Option<&str>) -> String {
    let label = match item {
        Some(i) => format!("Gate · hasami · {activity} · {i}"),
        None => format!("Gate · hasami · {activity}"),
    };
    checked("gate", label)
}

/// The validator's label: `Validator · {activity}`, with ` · {count} tests` once a suite exists.
pub fn floor_label_validator(activity: &str, tests: Option<u64>) -> String {
    let label = match tests {
        Some(n) => format!("Validator · {activity} · {n} tests"),
        None => format!("Validator · {activity}"),
    };
    checked("validator", label)
}

/// A floor time, `YYYY-MM-DD HH:MM` in UTC, from Unix seconds.
pub fn floor_time(unix_seconds: u64) -> String {
    let days = (unix_seconds / 86_400) as i64;
    let secs = unix_seconds % 86_400;
    // Howard Hinnant's civil_from_days.
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!("{y:04}-{m:02}-{d:02} {:02}:{:02}", secs / 3600, secs % 3600 / 60)
}

/// `HH:MM` in Pacific time, 24 hours, from Unix seconds: UTC-7 in daylight time, else UTC-8.
fn pacific_hhmm(unix_seconds: u64) -> String {
    let offset = if pacific_daylight(unix_seconds) { 7 } else { 8 };
    let local = unix_seconds as i64 - offset * 3_600;
    format!("{:02}:{:02}", local.rem_euclid(86_400) / 3_600, local.rem_euclid(3_600) / 60)
}

/// Is `unix_seconds` in Pacific daylight time? The US rule: from 02:00 PST on the second Sunday
/// of March, 10:00 UTC, to 02:00 PDT on the first Sunday of November, 09:00 UTC.
fn pacific_daylight(unix_seconds: u64) -> bool {
    let t = unix_seconds as i64;
    // The year by 365-day years from 1970. It runs ahead of the calendar only in the last days
    // of December, which are outside daylight time in either year.
    let year = 1970 + t / 86_400 / 365;
    let march_1 = march_1(year);
    let start = (sunday_on_or_after(march_1) + 7) * 86_400 + 10 * 3_600;
    let end = sunday_on_or_after(march_1 + 245) * 86_400 + 9 * 3_600;
    (start..end).contains(&t)
}

/// Days from 1970-01-01 to 1 March of `year`, for 1970 to 2099, where every fourth year is a
/// leap year. 1 November is 245 days later.
fn march_1(year: i64) -> i64 {
    (year - 1970) * 365 + (year - 1968) / 4 + 59
}

/// The first Sunday on or after `days` from 1970-01-01, which was a Thursday.
fn sunday_on_or_after(days: i64) -> i64 {
    days + (3 - days).rem_euclid(7)
}

/// The unlock of 2026's day 1: 2026-12-01 05:00 UTC, midnight EST.
const DAY1_UNLOCK: u64 = 1_796_101_200;

/// The latest AoC 2026 day unlocked at `now` (Unix seconds), from 1 to 25: each day unlocks at
/// midnight EST, 05:00 UTC. `None` before day 1.
pub fn unlocked_day(now: u64) -> Option<u8> {
    let since = now.checked_sub(DAY1_UNLOCK)?;
    Some((since / 86_400 + 1).min(25) as u8)
}

/// The AoC unlock station's label: `AoC 2026 · day {day} unlocked {time}`, for the latest day
/// unlocked at `now`.
pub fn floor_label_aoc_in(now: u64) -> String {
    let label = match unlocked_day(now) {
        Some(day) => {
            let at = DAY1_UNLOCK + u64::from(day - 1) * 86_400;
            format!("AoC 2026 · day {day} unlocked {}", floor_time(at))
        }
        None => String::new(),
    };
    checked("aoc_in", label)
}

/// The intake station's label: `Intake · hasami · last run {time}, {outcome}`.
pub fn floor_label_intake(at: u64, outcome: &str) -> String {
    checked("intake", format!("Intake · hasami · last run {}, {outcome}", floor_time(at)))
}

/// The submit station's label: `Submit · last: {verdict word}, {time}`.
pub fn floor_label_submit(verdict: &str, at: u64) -> String {
    checked("submit", format!("Submit · last: {verdict}, {}", floor_time(at)))
}

/// The AoC verdicts station's label: `AoC verdicts · {stars} stars`.
pub fn floor_label_aoc_out(stars: u64) -> String {
    checked("aoc_out", format!("AoC verdicts · {stars} stars"))
}

/// The issue thread station's label: `Issue thread · {count} open`.
pub fn floor_label_thread(open: u64) -> String {
    checked("thread", format!("Issue thread · {open} open"))
}

/// The result comment station's label: `Result comment · {count} pending`.
pub fn floor_label_result(pending: u64) -> String {
    checked("result", format!("Result comment · {pending} pending"))
}

/// The suite check station's label: `Suite check · last: {rig} passed {n} of {m}`, or
/// `Suite check · last: {rig} failed`; with no rig, `Suite check · last: failed`, or the
/// station's name alone before any check.
pub fn floor_label_check(last: Option<(&str, Option<(u64, u64)>)>) -> String {
    let label = match last {
        Some((rig, Some((n, m)))) => format!("Suite check · last: {rig} passed {n} of {m}"),
        Some((rig, None)) => format!("Suite check · last: {rig} failed"),
        None => String::new(),
    };
    checked("check", label)
}

/// The proxy station's label: `LiteLLM proxy · {count} runs · ${spend} of ${cap}`.
pub fn floor_label_proxy(runs: u64, spend: f64, cap: f64) -> String {
    if !spend.is_finite() || !cap.is_finite() || spend < 0.0 || cap < 0.0 {
        return checked("proxy", String::new());
    }
    checked("proxy", format!("LiteLLM proxy · {runs} runs · ${spend:.2} of ${cap:.2}"))
}

#[derive(Debug, Clone, PartialEq)]
enum Token {
    Lit(String),
    Hole(String),
}

fn tokens(template: &str) -> Vec<Token> {
    let mut out = Vec::new();
    let mut rest = template;
    while let Some(open) = rest.find('{') {
        if open > 0 {
            out.push(Token::Lit(rest[..open].to_string()));
        }
        let close = rest[open..].find('}').map_or(rest.len(), |c| open + c);
        out.push(Token::Hole(rest[open + 1..close].to_string()));
        rest = rest.get(close + 1..).unwrap_or("");
    }
    if !rest.is_empty() {
        out.push(Token::Lit(rest.to_string()));
    }
    out
}

fn matches(tokens: &[Token], s: &str) -> bool {
    match tokens.split_first() {
        None => s.is_empty(),
        Some((Token::Lit(l), rest)) => s.strip_prefix(l.as_str()).is_some_and(|r| matches(rest, r)),
        Some((Token::Hole(kind), rest)) => {
            (1..=s.len()).filter(|&end| s.is_char_boundary(end)).any(|end| hole_holds(kind, &s[..end]) && matches(rest, &s[end..]))
        }
    }
}

fn hole_holds(kind: &str, v: &str) -> bool {
    match kind {
        "day" => is_count(v) && v.parse::<u8>().is_ok_and(|d| (1..=25).contains(&d)),
        "time" => is_time(v),
        "hhmm" => is_hhmm(v),
        "outcome" => JOB_OUTCOMES.contains(&v),
        "count" => is_count(v),
        "percent" => is_count(v) && v.parse::<u8>().is_ok_and(|p| p <= 100),
        "money" => is_money(v),
        "item" => is_item(v),
        "activity" => activity::code(v).is_some(),
        "rig" => is_rig_name(v),
        "harness" | "model" => is_id(v),
        "verdict" => is_verdict_word(v),
        "updown" => matches!(v, "up" | "down"),
        _ => false,
    }
}

/// A count: up to seven digits, without a leading zero.
fn is_count(v: &str) -> bool {
    (1..=7).contains(&v.len()) && v.bytes().all(|b| b.is_ascii_digit()) && (v == "0" || !v.starts_with('0'))
}

/// Money: a count with up to two decimals.
fn is_money(v: &str) -> bool {
    match v.split_once('.') {
        None => is_count(v),
        Some((i, f)) => is_count(i) && (1..=2).contains(&f.len()) && f.bytes().all(|b| b.is_ascii_digit()),
    }
}

/// A time: `HH:MM`, or `YYYY-MM-DD HH:MM`.
fn is_time(v: &str) -> bool {
    match v.split_once(' ') {
        None => is_hhmm(v),
        Some((d, t)) => crate::status::is_date(d) && is_hhmm(t),
    }
}

/// A time of day: `HH:MM`, 24 hours, two digits each.
fn is_hhmm(s: &str) -> bool {
    let b = s.as_bytes();
    b.len() == 5
        && b[2] == b':'
        && s[..2].parse::<u8>().is_ok_and(|h| h < 24)
        && s[3..].parse::<u8>().is_ok_and(|m| m < 60)
        && s.bytes().enumerate().all(|(i, c)| i == 2 || c.is_ascii_digit())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_fixed_station_accepts_its_name_alone() {
        for s in STATIONS.iter().chain(BACKENDS) {
            let name = station_name(s).unwrap();
            assert!(is_station_label(s, &name), "{s}");
        }
    }

    #[test]
    fn templates_check_their_holes() {
        assert!(is_station_label("aoc_in", "AoC 2026 · day 5 unlocked 21:00"));
        assert!(!is_station_label("aoc_in", "AoC 2026 · day 26 unlocked 21:00"));
        assert!(is_station_label("intake", "Intake · hasami · last run 2026-12-05 21:00, ok"));
        assert!(!is_station_label("intake", "Intake · hasami · last run 48151623420, ok"));
        assert!(is_station_label("submit", "Submit · last: too-high, 21:03"));
        assert!(is_station_label("aoc_out", "AoC verdicts · 9 stars"));
        assert!(!is_station_label("aoc_out", "AoC verdicts · 48151623420 stars"));
        assert!(is_station_label("check", "Suite check · last: rig-a passed 12 of 12"));
        assert!(is_station_label("validator", "Validator · writing suite · 12 tests"));
        assert!(is_station_label("gate", "Gate · hasami · rebuilding · day-05-part-1"));
        assert!(!is_station_label("gate", "Gate · hasami · napping"));
        assert!(!is_station_label("proxy", "LiteLLM proxy · 1 runs · $1.234 of $100"));
    }

    #[test]
    fn a_budget_out_seat_has_its_own_label() {
        assert_eq!(floor_label_rig_budget_out("rig-b", "pi", "claude-opus-5-5"), "rig-b · pi · claude-opus-5-5 · budget-out");
        assert_eq!(floor_label_validator_budget_out(), "Validator · budget-out");
        assert!(!is_station_label("rig-b", "rig-b · pi · claude-opus-5-5 · broke"));
        assert_eq!(floor_label_rig_budget_out("controller", "pi", "x"), "");
    }

    #[test]
    fn a_dated_time_needs_both_a_valid_date_and_a_valid_clock() {
        assert!(is_station_label("intake", "Intake · hasami · last run 2026-12-05 21:00, ok"));
        assert!(!is_station_label("intake", "Intake · hasami · last run 2026-12-05 24:00, ok"));
        assert!(!is_station_label("intake", "Intake · hasami · last run 2026-13-05 21:00, ok"));
    }

    #[test]
    fn pacific_time_springs_forward_at_two_on_the_second_sunday_of_march() {
        // 2026: March 1 is a Sunday, so the second Sunday is March 8.
        assert_eq!(pacific_hhmm(1_772_963_999), "01:59");
        assert_eq!(pacific_hhmm(1_772_964_000), "03:00");
        // 2027: March 1 is a Monday, so the second Sunday is March 14.
        assert_eq!(pacific_hhmm(1_805_018_399), "01:59");
        assert_eq!(pacific_hhmm(1_805_018_400), "03:00");
    }

    #[test]
    fn pacific_time_falls_back_at_two_on_the_first_sunday_of_november() {
        // 2026: November 1 is a Sunday.
        assert_eq!(pacific_hhmm(1_793_523_599), "01:59");
        assert_eq!(pacific_hhmm(1_793_523_600), "01:00");
        // 2027: November 1 is a Monday, so the first Sunday is November 7.
        assert_eq!(pacific_hhmm(1_825_577_999), "01:59");
        assert_eq!(pacific_hhmm(1_825_578_000), "01:00");
    }

    #[test]
    fn pacific_time_is_zero_padded_on_a_24_hour_clock() {
        assert_eq!(pacific_hhmm(1_800_000_300), "00:05", "2027-01-15 08:05 UTC");
        assert_eq!(pacific_hhmm(1_800_048_300), "13:25", "2027-01-15 21:25 UTC");
        assert_eq!(pacific_hhmm(1_815_682_020), "13:07", "2027-07-15 20:07 UTC");
        assert_eq!(pacific_hhmm(1_798_790_340), "23:59", "2027-01-01 07:59 UTC, still 2026 in Pacific time");
    }

    #[test]
    fn bladerunner_has_its_three_words_and_carries_a_line() {
        for w in HOST_STATES {
            assert_eq!(floor_label_bladerunner(w), format!("BladeRunner14 · {w}"));
            assert!(is_station_label("bladerunner", &format!("BladeRunner14 · {w}")));
        }
        assert_eq!(floor_label_bladerunner("asleep"), "BladeRunner14");
        assert_eq!(station_name("bladerunner").as_deref(), Some("BladeRunner14"));
        assert!(is_station("bladerunner") && is_line("bladerunner"));
        assert!(!is_station_label("bladerunner", "bladerunner · omp · m · idle"), "not a rig's label");
        assert_eq!(floor_label_rig("bladerunner", "omp", "m", "idle", None), "", "no rig takes the station's name");
    }

    #[test]
    fn labels_fall_back_to_the_station_name() {
        assert_eq!(floor_label_gate("idle", None), "Gate · hasami · idle");
        assert_eq!(floor_label_gate("napping", None), "Gate");
        assert_eq!(floor_label_validator("writing suite", Some(4)), "Validator · writing suite · 4 tests");
        assert_eq!(floor_label_backend("studio-omlx", None, 0, None), "studio-omlx");
        assert_eq!(floor_label_backend("devai-vllm", Some(true), 0, Some((0, 0, f64::NAN))), "devai-vllm · up · 0 waiting");
    }
}
