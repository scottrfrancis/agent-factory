//! Acceptance tests for B-81, the retirement of the HOLD file (docs/line-backlogs.md, 2.5) and
//! B-65's hold rules carried over to `control.json`. Tests call the controller functions that
//! decide held lines, not a pass.
//!
//! API assumed, in the `controller` crate (re-exported at its root, beside `held_lines`):
//!
//! * `HOLD_MIGRATED: &str = "HOLD.migrated"`, next to the existing `HOLD_FILE`.
//! * `migrate_hold(home: &Path, rigs: &[String]) -> Result<HoldMigration, factory_core::Error>`:
//!   reads `<home>/HOLD` (B-65's format: one rig name per line, blank lines and `#` lines
//!   ignored, as `held_lines` reads it). For each name in `rigs` (config keys such as `rig-g`) it
//!   sets `stop` in `<home>/lines/<L>/control.json`, where the line is the letter after
//!   `rig-`, uppercase (`rig-g` is line G), keeping every other field already there. Then it
//!   renames `HOLD` to `HOLD.migrated`, whose text is the old text unchanged, so a name that
//!   `rigs` does not hold is kept there, and appends a line naming it to `<home>/logs/controller.log`.
//!   `HoldMigration { stopped: Vec<String>, unknown: Vec<String> }` lists line letters and
//!   unknown names, in the file's order, each once. With no `HOLD` it does nothing and returns
//!   both empty, so it is idempotent.
//! * `held_now(home: &Path, rigs: &[String], named: bool) -> Vec<String>`: the config keys of
//!   the rigs held now, in `rigs` order: the migration first (the first read), then every rig
//!   whose line is stopped in its `control.json` or has any rig of its line (`G1`, `B3`) stopped.
//!   `named` is true for a rerun limited to named lines, and then nothing is held (B-65: naming
//!   a line is the choice to run it). `skip_held` calls it in place of reading the HOLD file.
//!
//! The line files come from `factory_core::line` (see factory-core's b81 tests).

use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

use controller::{HOLD_FILE, HOLD_MIGRATED, held_now, migrate_hold};
use factory_core::line::{Control, Controller, Fill, LineReader, Switch};

static N: AtomicUsize = AtomicUsize::new(0);

fn home() -> PathBuf {
    let dir = std::env::temp_dir().join(format!("af-b81-home-{}-{}", std::process::id(), N.fetch_add(1, Ordering::SeqCst)));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn rigs() -> Vec<String> {
    ["rig-a", "rig-b", "rig-c", "rig-d", "rig-g"].iter().map(|s| s.to_string()).collect()
}

fn names(v: &[&str]) -> Vec<String> {
    v.iter().map(|s| s.to_string()).collect()
}

fn control(home: &std::path::Path, line: &str) -> Control {
    LineReader::open(&home.join("lines").join(line)).unwrap().control().unwrap()
}

const LIVE_HOLD: &str = "# Lines kept out of the run (B-65), one per line.\n# rig-g is off the floor (ADR-0017)\nrig-g\n\n  rig-d  \n";

#[test]
fn hold_naming_rig_g_and_rig_d_becomes_two_stopped_lines_and_the_file_is_renamed() {
    let home = home();
    fs::write(home.join(HOLD_FILE), LIVE_HOLD).unwrap();
    let m = migrate_hold(&home, &rigs()).unwrap();
    assert_eq!(m.stopped, names(&["G", "D"]));
    assert!(m.unknown.is_empty());
    assert_eq!(control(&home, "G").line, Switch::Stop);
    assert_eq!(control(&home, "D").line, Switch::Stop);
    assert!(!home.join("HOLD").exists());
    assert_eq!(fs::read_to_string(home.join("HOLD.migrated")).unwrap(), LIVE_HOLD);
    assert_eq!(HOLD_MIGRATED, "HOLD.migrated");
    // The raw file says stop.
    let raw: serde_json::Value = serde_json::from_slice(&fs::read(home.join("lines/G/control.json")).unwrap()).unwrap();
    assert_eq!(raw["line"], "stop");
}

#[test]
fn a_line_not_named_stays_running_and_gets_no_files() {
    let home = home();
    fs::write(home.join(HOLD_FILE), LIVE_HOLD).unwrap();
    migrate_hold(&home, &rigs()).unwrap();
    for line in ["A", "B", "C"] {
        assert_eq!(control(&home, line).line, Switch::Run, "line {line}");
        assert!(!home.join("lines").join(line).join("control.json").exists(), "line {line} was not named");
    }
}

#[test]
fn a_stop_keeps_the_other_fields_of_an_existing_control_file() {
    let home = home();
    let c = Controller::open(&home.join("lines/G")).unwrap();
    let mut before = Control::default();
    before.fill = Fill::Manual;
    before.pin = Some("b5942d41".into());
    before.rigs.insert("G1".into(), Switch::Run);
    c.write_control(&before).unwrap();
    fs::write(home.join(HOLD_FILE), "rig-g\n").unwrap();
    migrate_hold(&home, &rigs()).unwrap();
    let after = control(&home, "G");
    assert_eq!(after.line, Switch::Stop);
    assert_eq!(after.fill, Fill::Manual);
    assert_eq!(after.pin.as_deref(), Some("b5942d41"));
    assert_eq!(after.rigs.get("G1"), Some(&Switch::Run));
}

#[test]
fn an_unknown_name_is_kept_in_the_migrated_file_and_logged_not_lost() {
    let home = home();
    fs::write(home.join(HOLD_FILE), "rig-g\nrig-zz\n").unwrap();
    let m = migrate_hold(&home, &rigs()).unwrap();
    assert_eq!(m.stopped, names(&["G"]));
    assert_eq!(m.unknown, names(&["rig-zz"]));
    assert!(fs::read_to_string(home.join("HOLD.migrated")).unwrap().contains("rig-zz"));
    let log = fs::read_to_string(home.join("logs/controller.log")).unwrap();
    assert!(log.contains("rig-zz"), "the log names it: {log:?}");
    assert!(!home.join("lines/ZZ").exists() && !home.join("lines/Z").exists(), "no line is made for it");
}

#[test]
fn the_migration_is_idempotent_and_does_not_restop_a_line_started_since() {
    let home = home();
    fs::write(home.join(HOLD_FILE), LIVE_HOLD).unwrap();
    let first = migrate_hold(&home, &rigs()).unwrap();
    assert_eq!(first.stopped.len(), 2);

    // Scott starts line G again; the next read must not stop it again.
    Controller::open(&home.join("lines/G")).unwrap().write_control(&Control::default()).unwrap();
    let second = migrate_hold(&home, &rigs()).unwrap();
    assert!(second.stopped.is_empty() && second.unknown.is_empty());
    assert_eq!(control(&home, "G").line, Switch::Run);
    assert_eq!(control(&home, "D").line, Switch::Stop);
    assert_eq!(fs::read_to_string(home.join("HOLD.migrated")).unwrap(), LIVE_HOLD);
}

#[test]
fn a_home_without_a_hold_file_migrates_nothing() {
    let home = home();
    let m = migrate_hold(&home, &rigs()).unwrap();
    assert!(m.stopped.is_empty() && m.unknown.is_empty());
    assert!(!home.join("HOLD.migrated").exists());
    assert!(!home.join("lines").exists());
}

// ---- B-65's rules, carried to control.json -----------------------------------------------

#[test]
fn the_first_read_of_held_lines_does_the_migration() {
    let home = home();
    fs::write(home.join(HOLD_FILE), LIVE_HOLD).unwrap();
    assert_eq!(held_now(&home, &rigs(), false), names(&["rig-d", "rig-g"]));
    assert!(home.join("HOLD.migrated").is_file() && !home.join("HOLD").exists());
    // And the next read, with no file, gives the same answer from control.json.
    assert_eq!(held_now(&home, &rigs(), false), names(&["rig-d", "rig-g"]));
}

#[test]
fn a_line_stopped_in_its_control_file_is_held() {
    let home = home();
    assert!(held_now(&home, &rigs(), false).is_empty());
    let c = Controller::open(&home.join("lines/B")).unwrap();
    c.write_control(&Control { line: Switch::Stop, ..Control::default() }).unwrap();
    assert_eq!(held_now(&home, &rigs(), false), names(&["rig-b"]));
    c.write_control(&Control::default()).unwrap();
    assert!(held_now(&home, &rigs(), false).is_empty(), "started again");
}

#[test]
fn a_stopped_rig_holds_its_whole_line() {
    let home = home();
    let c = Controller::open(&home.join("lines/B")).unwrap();
    let mut ctl = Control::default();
    ctl.rigs.insert("B3".into(), Switch::Stop);
    ctl.rigs.insert("B1".into(), Switch::Run);
    c.write_control(&ctl).unwrap();
    assert_eq!(held_now(&home, &rigs(), false), names(&["rig-b"]));
}

#[test]
fn a_rerun_limited_to_named_lines_seats_them_even_when_held() {
    let home = home();
    fs::write(home.join(HOLD_FILE), LIVE_HOLD).unwrap();
    assert!(held_now(&home, &rigs(), true).is_empty(), "named: nothing held");
    // The migration still ran, so a later live part holds them.
    assert_eq!(held_now(&home, &rigs(), false), names(&["rig-d", "rig-g"]));
}

#[test]
fn held_rigs_come_in_the_rig_config_order_and_only_rigs_the_config_holds() {
    let home = home();
    for line in ["G", "A", "Q"] {
        Controller::open(&home.join("lines").join(line)).unwrap().write_control(&Control { line: Switch::Stop, ..Control::default() }).unwrap();
    }
    assert_eq!(held_now(&home, &rigs(), false), names(&["rig-a", "rig-g"]), "line Q has no rig in the config");
}
