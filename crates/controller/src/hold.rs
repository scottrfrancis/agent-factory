//! The hold file's retirement (B-81, docs/line-backlogs.md 2.5). On its first read the
//! controller moves each line `$AF_HOME/HOLD` names into that line's `control.json` as `stop`,
//! and renames the file `HOLD.migrated`. From then on a line is held while its `control.json`
//! stops it or any of its rigs, and B-65's rules carry over: a held line gets no seat on a part,
//! and a rerun limited to named lines seats them even when held.

use std::fs;
use std::io::{ErrorKind, Write};
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

use factory_core::Error;
use factory_core::line::{Controller, LINES_DIR, LineReader, Switch};

use crate::part::{HOLD_FILE, held_lines};

/// The name the hold file takes once its lines have moved into their `control.json`.
pub const HOLD_MIGRATED: &str = "HOLD.migrated";

/// What [`migrate_hold`] did: the lines it stopped, by letter, and the names the rig config does
/// not hold, each in the file's order and once.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct HoldMigration {
    pub stopped: Vec<String>,
    pub unknown: Vec<String>,
}

/// Moves the lines `<home>/HOLD` names into their `control.json`: for each name `rigs` holds, it
/// sets the line's switch to `stop` and keeps every other field. Then it renames the file
/// `HOLD.migrated`, its text unchanged, so a name `rigs` does not hold is kept there, and logs the
/// move in `logs/controller.log`. With no `HOLD` it does nothing, so a line started since a first
/// call is not stopped again by a second.
pub fn migrate_hold(home: &Path, rigs: &[String]) -> Result<HoldMigration, Error> {
    let path = home.join(HOLD_FILE);
    let text = match fs::read_to_string(&path) {
        Ok(text) => text,
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(HoldMigration::default()),
        Err(e) => return Err(Error::Line(format!("{}: {e}", path.display()))),
    };
    let (held, mut unknown) = held_lines(&text, rigs);
    let mut stopped = Vec::new();
    for rig in held {
        let Some(line) = line_of(&rig) else {
            unknown.push(rig);
            continue;
        };
        let handle = Controller::open(&home.join(LINES_DIR).join(&line))?;
        let mut control = handle.control()?;
        control.line = Switch::Stop;
        handle.write_control(&control)?;
        if !stopped.contains(&line) {
            stopped.push(line);
        }
    }
    let migrated = home.join(HOLD_MIGRATED);
    fs::rename(&path, &migrated).map_err(|e| Error::Line(format!("{}: {e}", migrated.display())))?;
    log(
        home,
        &format!("{HOLD_FILE} moved to {HOLD_MIGRATED}: lines {stopped:?} stopped in their control.json; names config/rigs.toml does not hold, kept there: {unknown:?}"),
    );
    Ok(HoldMigration { stopped, unknown })
}

/// The config keys of the rigs held now, in `rigs` order. The first read moves the hold file into
/// the lines' `control.json` ([`migrate_hold`]), and a rig is then held while its line, or any rig
/// of its line, is stopped there. A rerun limited to named lines (`named`) holds nothing: naming a
/// line is the choice to run it (B-65). An error holds rather than seats: a hold file that could
/// not be moved still holds its names, and a line whose `control.json` cannot be read is held.
pub fn held_now(home: &Path, rigs: &[String], named: bool) -> Vec<String> {
    let unmoved = match migrate_hold(home, rigs) {
        Ok(_) => Vec::new(),
        Err(e) => {
            log(home, &format!("{HOLD_FILE} not moved to the lines' control.json: {e}"));
            fs::read_to_string(home.join(HOLD_FILE)).map(|text| held_lines(&text, rigs).0).unwrap_or_default()
        }
    };
    if named {
        return Vec::new();
    }
    let stopped = |rig: &str| {
        let Some(line) = line_of(rig) else { return false };
        match LineReader::open(&home.join(LINES_DIR).join(&line)).and_then(|r| r.control()) {
            Ok(control) => control.stopped(),
            Err(e) => {
                log(home, &format!("line {line}: control.json cannot be read, so the line is stopped: {e}"));
                true
            }
        }
    };
    rigs.iter().filter(|&rig| unmoved.contains(rig) || stopped(rig)).cloned().collect()
}

/// The line a rig config key names: the letter after `rig-`, uppercase (`rig-g` is line G), since
/// `config/rigs.toml` keeps its keys until after 25 December (docs/line-backlogs.md 2.1).
fn line_of(rig: &str) -> Option<String> {
    let letter = rig.strip_prefix("rig-")?;
    (!letter.is_empty() && letter.chars().all(|c| c.is_ascii_alphanumeric())).then(|| letter.to_ascii_uppercase())
}

/// Appends `msg` to `<home>/logs/controller.log`, as the controller's own log does.
fn log(home: &Path, msg: &str) {
    let secs = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    let dir = home.join("logs");
    let _ = fs::create_dir_all(&dir).and_then(|()| {
        let mut f = fs::OpenOptions::new().create(true).append(true).open(dir.join("controller.log"))?;
        f.write_all(format!("{secs} {msg}\n").as_bytes())
    });
}
