//! Acceptance tests for B-84's side of the line runner (docs/line-backlogs.md 2.4, 2.10 and 2.13
//! step 1, and section 5's B-84): a part 2 item starts from its part 1 item's crate, the systemd
//! unit that runs a line's runner, and the version of a runner started through its line's pin. The
//! fakes, the item bundle and `af-line`'s interface are B-82's (tests/b82_common/mod.rs and the
//! header of b82_dev_runner.rs).
//!
//! # A part 2 item (B-78's rule that a rerun's part 2 starts from the same rerun's part 1 crate)
//!
//! An item with `start = "after"` starts from the crate its `after` item's run left,
//! `runs/<after>/crate/`: the runner copies that directory into the item's own crate before its
//! first node runs, and then the node's `work/` files over it, so the item's own recipe wins. The
//! part 1 run's directory is left as it was. A crate is a `Cargo.toml` at the root of
//! `runs/<after>/crate/`, as the pass's `has_crate` reads a workspace. When `after` is empty, or its
//! result left no crate, the item ends `no part 1` without running: no container starts. An item
//! whose `after` has no result yet is passed over, as B-81's `next` says.
//!
//! # The unit, `systemd/af-line@.service`
//!
//! A user template unit, one instance per line (`af-line@G.service`): `ExecStart=%h/af/lines/%i/bin/af-line %i`,
//! `Restart=always`, and `KillMode=mixed`, so a stop sends `SIGTERM` to the runner alone, which
//! then kills its own container or ends its `ssh` session and writes `interrupted` (B-82), rather
//! than every process of the unit at once. `[Install]` has `WantedBy=default.target`. The unit
//! sets no `AF_LINE_VERSION`: the runner's environment is otherwise B-82's defaults (`HOME`,
//! `AF_HOME` defaulting to `$HOME/af`, dev's env file).
//!
//! # A runner's version when it is started through its line's link
//!
//! `controller line <L> pin SHA` (B-83) points `lines/<L>/bin/af-line` at `$AF_HOME/bin/af-line-<SHA>`
//! and writes the pin, and writes no other file. The unit starts the link with no
//! `AF_LINE_VERSION`. So with no `AF_LINE_VERSION`, a runner takes its version from its own
//! executable's file name, `af-line-<SHA>`, its path resolved through links (on Linux,
//! `std::env::current_exe`); an executable named otherwise has no version and matches no pin, as
//! B-82 says. `AF_LINE_VERSION`, when set, still wins. Without this, a pinned line's runner would
//! give way to its own pin, exit and be restarted for ever.

mod b82_common;

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use b82_common::*;
use factory_core::line::{Control, End, LineResult, Runner};

/// Writes what `af-line` left for part 1 item `id`: its crate's files and its result `end`.
fn part1_left(w: &World, id: &str, crate_files: &[(&str, &str)], end: End) {
    let r = Runner::open(&w.dir).unwrap();
    for (path, text) in crate_files {
        r.write_run_file(id, &format!("crate/{path}"), text.as_bytes()).unwrap();
    }
    r.write_result(&LineResult { item: id.into(), end, tokens: 15, seconds: 40, detail: String::new() }).unwrap();
}

const PART1_MAIN: &str = "// part 1's code\nfn main() {}\n";

fn part1_crate() -> Vec<(&'static str, &'static str)> {
    vec![
        ("Cargo.toml", "[workspace]\nmembers = [\"day05\"]\n"),
        ("day05/Cargo.toml", "[package]\nname = \"day05\"\nversion = \"0.1.0\"\nedition = \"2024\"\n"),
        ("day05/src/main.rs", PART1_MAIN),
        ("PLAN.md", "# Plan\n\nPart 1.\n"),
        ("AGENTS.md", "PART 1 RECIPE\n"),
    ]
}

/// Part 2 item `id` of the day, after `after`, starting from its crate, with `PART 2 RECIPE` as
/// its node's `work/AGENTS.md`.
fn part2(w: &World, id: &str, after: &str) -> factory_core::line::Item {
    let mut item = w.make(id, Place::Dev);
    let bundle = w.dir.join("items").join(id);
    fs::create_dir_all(bundle.join("nodes/G1/work")).unwrap();
    fs::write(bundle.join("nodes/G1/work/AGENTS.md"), "PART 2 RECIPE\n").unwrap();
    item.pin = pin_of(&bundle);
    item.part = 2;
    item.after = after.into();
    item.start = "after".into();
    item
}

fn read(path: &Path) -> String {
    fs::read_to_string(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

// ---- part 2 -----------------------------------------------------------------------------------

#[test]
fn a_part_2_item_starts_from_the_crate_its_part_1_item_left() {
    let w = World::new("after-crate");
    let p1 = w.make("G-0001", Place::Dev);
    w.push(&p1);
    part1_left(&w, "G-0001", &part1_crate(), End::Done);
    w.push(&part2(&w, "G-0002", "G-0001"));
    let mut p = w.once();
    assert_eq!(p.wait(60).code(), Some(0), "{}", w.said());
    assert_eq!(w.end("G-0002").as_deref(), Some("done"), "{}", w.said());
    let work = w.seen(&dev_name("G-0002"), "work");
    for f in ["Cargo.toml", "PLAN.md", "day05"] {
        assert!(work.lines().any(|l| l == f), "the container starts with part 1's {f}: {work:?}");
    }
    let crate_dir = w.dir.join("runs/G-0002/crate");
    assert_eq!(read(&crate_dir.join("day05/src/main.rs")), PART1_MAIN, "part 1's code is part 2's start");
    assert_eq!(read(&crate_dir.join("AGENTS.md")), "PART 2 RECIPE\n", "the item's own recipe is laid over part 1's crate");
    assert_eq!(read(&w.dir.join("runs/G-0001/crate/day05/src/main.rs")), PART1_MAIN, "part 1's run directory is left as it was");
    assert!(w.dir.join("runs/G-0001/crate/Cargo.toml").is_file());
}

#[test]
fn a_part_2_item_whose_part_1_left_no_crate_ends_no_part_1_and_starts_no_container() {
    let w = World::new("after-no-crate");
    let p1 = w.make("G-0001", Place::Dev);
    w.push(&p1);
    part1_left(&w, "G-0001", &[("notes.txt", "no crate here\n")], End::Done);
    w.push(&part2(&w, "G-0002", "G-0001"));
    w.add_dev("G-0003");
    let mut p = w.once();
    assert_eq!(p.wait(60).code(), Some(0), "{}", w.said());
    assert_eq!(w.end("G-0002").as_deref(), Some("no part 1"), "{}", w.said());
    assert!(w.docker_runs_of(&dev_name("G-0002")).is_empty(), "{:?}", w.docker_calls());
    assert_eq!(w.end("G-0003").as_deref(), Some("done"), "the runner goes on to the next item");
}

#[test]
fn a_part_2_item_with_no_part_1_item_ends_no_part_1_and_starts_no_container() {
    let w = World::new("after-none");
    w.push(&part2(&w, "G-0001", ""));
    w.add_dev("G-0002");
    let mut p = w.once();
    assert_eq!(p.wait(60).code(), Some(0), "{}", w.said());
    assert_eq!(w.end("G-0001").as_deref(), Some("no part 1"), "{}", w.said());
    assert!(w.docker_runs_of(&dev_name("G-0001")).is_empty(), "{:?}", w.docker_calls());
    assert_eq!(w.end("G-0002").as_deref(), Some("done"), "the runner goes on to the next item");
}

// ---- the unit -----------------------------------------------------------------------------------

/// The unit's `key=value` lines, as `(section, key, value)`.
fn unit_lines() -> Vec<(String, String, String)> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../systemd/af-line@.service");
    let text = fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let mut section = String::new();
    let mut out = Vec::new();
    for line in text.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#') && !l.starts_with(';')) {
        if let Some(s) = line.strip_prefix('[').and_then(|s| s.strip_suffix(']')) {
            section = s.to_string();
        } else if let Some((k, v)) = line.split_once('=') {
            out.push((section.clone(), k.trim().to_string(), v.trim().to_string()));
        }
    }
    out
}

fn values(lines: &[(String, String, String)], section: &str, key: &str) -> Vec<String> {
    lines.iter().filter(|(s, k, _)| s == section && k == key).map(|(_, _, v)| v.clone()).collect()
}

#[test]
fn the_unit_starts_the_lines_pinned_runner_restarts_it_and_stops_the_runner_alone() {
    let u = unit_lines();
    assert_eq!(values(&u, "Service", "ExecStart"), ["%h/af/lines/%i/bin/af-line %i"]);
    assert_eq!(values(&u, "Service", "Restart"), ["always"]);
    assert_eq!(values(&u, "Service", "KillMode"), ["mixed"], "a stop's SIGTERM goes to the runner, which ends its own run");
    assert_eq!(values(&u, "Install", "WantedBy"), ["default.target"], "a user unit");
    assert_eq!(values(&u, "Unit", "Description").len(), 1);
    assert!(values(&u, "Service", "Type").iter().all(|t| t != "oneshot"), "the runner is a long-running service");
    assert!(values(&u, "Service", "User").is_empty(), "a user unit names no user");
    assert!(
        !u.iter().any(|(_, k, v)| k.contains("AF_LINE_VERSION") || v.contains("AF_LINE_VERSION")),
        "the unit fixes no version: a pinned runner's version is its own: {u:?}"
    );
}

// ---- a pinned runner's version ------------------------------------------------------------------

/// Starts line G's runner as its unit does: the line's link `lines/G/bin/af-line`, with `G --once`,
/// `HOME`, `AF_HOME` and `PATH`, and no `AF_LINE_VERSION`. Waits for it to exit 0.
fn through_the_link(w: &World) {
    let mut c = Command::new(w.dir.join("bin/af-line"));
    c.args([LINE, "--once"])
        .env_clear()
        .env("HOME", &w.home)
        .env("AF_HOME", &w.af)
        .env("PATH", format!("{}:/usr/bin:/bin", w.bin.display()))
        .stdin(Stdio::null())
        .stdout(fs::File::create(w.root.join("af-line.out")).unwrap())
        .stderr(fs::File::create(w.root.join("af-line.err")).unwrap());
    let mut p = Proc { child: c.spawn().expect("the pinned runner starts") };
    assert_eq!(p.wait(60).code(), Some(0), "{}", w.said());
}

/// Installs a copy of `af-line` as `$AF_HOME/bin/af-line-<sha>`, as a deploy of the runner does.
fn install_runner(w: &World, sha: &str) -> PathBuf {
    let bin = w.af.join("bin");
    fs::create_dir_all(&bin).unwrap();
    let path = bin.join(format!("af-line-{sha}"));
    fs::copy(env!("CARGO_BIN_EXE_af-line"), &path).unwrap();
    fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
    path
}

#[test]
fn a_runner_started_through_its_lines_pin_takes_its_version_from_the_pinned_binary() {
    let w = World::new("pinned-link");
    let pinned = install_runner(&w, "abc1234");
    w.ctl.link_runner(&pinned).unwrap();
    w.write_control(&Control { pin: Some("abc1234".into()), ..Control::default() });
    w.add_dev("G-0001");
    through_the_link(&w);
    assert_eq!(w.end("G-0001").as_deref(), Some("done"), "the pinned runner runs its line's items: {}", w.said());

    // The control: pinned to another version, the same binary gives way and starts nothing.
    w.write_control(&Control { pin: Some("def5678".into()), ..Control::default() });
    w.add_dev("G-0002");
    through_the_link(&w);
    assert_eq!(w.end("G-0002"), None, "a runner gives way to a pin that is not its own: {}", w.said());
}
