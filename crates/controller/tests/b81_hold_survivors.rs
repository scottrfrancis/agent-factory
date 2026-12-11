//! Tests added after cargo-mutants found survivors in B-81's `crates/controller/src/hold.rs`
//! (diff from 5104a9d, line numbers at 3b981bc).
//!
//! * `migrate_hold` guard `kind == NotFound` -> true (37:19): a HOLD that cannot be read is an
//!   error, not an absent file.
//! * `line_of` `&&` -> `||` (97:25): a rig key whose suffix is not alphanumeric names no line.

use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

use controller::{HOLD_FILE, migrate_hold};

static N: AtomicUsize = AtomicUsize::new(0);

fn home() -> PathBuf {
    let dir = std::env::temp_dir().join(format!("af-b81-hs-{}-{}", std::process::id(), N.fetch_add(1, Ordering::SeqCst)));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn names(v: &[&str]) -> Vec<String> {
    v.iter().map(|s| s.to_string()).collect()
}

#[test]
fn a_hold_that_cannot_be_read_is_an_error() {
    let home = home();
    fs::create_dir_all(home.join(HOLD_FILE)).unwrap();
    assert!(migrate_hold(&home, &names(&["rig-g"])).is_err());
    assert!(home.join(HOLD_FILE).is_dir(), "left where it was");
    assert!(!home.join("lines").exists());
}

#[test]
fn no_hold_is_not_an_error() {
    let home = home();
    let m = migrate_hold(&home, &names(&["rig-g"])).unwrap();
    assert!(m.stopped.is_empty() && m.unknown.is_empty());
}

#[test]
fn a_rig_key_with_a_non_alphanumeric_suffix_is_unknown_and_stops_no_line() {
    let home = home();
    fs::write(home.join(HOLD_FILE), "rig-g-2\nrig-g/x\nrig-\nrig-b\n").unwrap();
    let m = migrate_hold(&home, &names(&["rig-g-2", "rig-g/x", "rig-", "rig-b"])).unwrap();
    assert_eq!(m.stopped, names(&["B"]));
    assert_eq!(m.unknown, names(&["rig-g-2", "rig-g/x", "rig-"]));
    assert!(!home.join("lines/G-2").exists());
    assert!(!home.join("lines/G").exists());
    assert!(!home.join("lines/G/X").exists());
}
