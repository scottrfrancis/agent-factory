//! `alarms`: one run of the alarms helper on hasami (docs/plan.md#control-tower, B-53), started
//! by `af-alarms.timer` every five minutes. It takes no arguments. `HOME` locates the factory's
//! files, `AF_ALARMS_CONFIG` the rules (default `~/af/agent-factory/config/alarms.toml`), and
//! `AF_ALARMS_NOW` fixes the clock in seconds since the epoch for tests.

use std::path::PathBuf;
use std::process::ExitCode;
use std::time::{SystemTime, UNIX_EPOCH};

fn main() -> ExitCode {
    if std::env::args().len() > 1 {
        eprintln!("usage: alarms");
        return ExitCode::from(2);
    }
    let Some(home) = std::env::var_os("HOME").map(PathBuf::from) else {
        eprintln!("alarms: HOME is not set");
        return ExitCode::FAILURE;
    };
    let config = std::env::var_os("AF_ALARMS_CONFIG")
        .map(PathBuf::from)
        .unwrap_or_else(|| home.join(alarms::program::DEFAULT_CONFIG));
    let now = match std::env::var("AF_ALARMS_NOW") {
        Ok(v) => match v.parse::<u64>() {
            Ok(n) => n,
            Err(_) => {
                eprintln!("alarms: AF_ALARMS_NOW {v:?} is not seconds since the epoch");
                return ExitCode::FAILURE;
            }
        },
        Err(_) => SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs()),
    };
    match alarms::program::run(&home, &config, now) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("alarms: {e}");
            ExitCode::FAILURE
        }
    }
}
