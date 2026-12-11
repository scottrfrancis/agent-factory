//! `af-line <L> [--once]`: line `<L>`'s runner on dev (B-82, docs/line-backlogs.md 2.4 and 2.10),
//! run by systemd as `af-line@<L>.service`; see [`controller::line_runner`].
//!
//! `AF_HOME` (default `$HOME/af`) holds `lines/<L>/` and `STOP`, the env file is
//! `$HOME/.config/agent-factory/env`, and the runner's own version is `AF_LINE_VERSION` when set,
//! or else the `<SHA>` of its executable's name, `af-line-<SHA>`, through the line's link to the
//! pinned binary that its systemd unit starts (B-84). `--once` returns as soon as the line can start nothing,
//! for tests. A `SIGTERM` ends the running item as `interrupted` and exits 0.

use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::atomic::{AtomicBool, Ordering};

use controller::line_runner::{self, LineRunner};

/// Set by `SIGTERM`, as systemd stops the unit. The loop and the running Strategy look at it.
static TERM: AtomicBool = AtomicBool::new(false);

/// `SIGTERM`, the same number on Linux and macOS.
const SIGTERM: i32 = 15;

// libc's `signal`, which std links on Linux and macOS; the vendored set has no signal crate.
unsafe extern "C" {
    fn signal(signum: i32, handler: extern "C" fn(i32)) -> usize;
}

extern "C" fn on_term(_: i32) {
    TERM.store(true, Ordering::SeqCst);
}

fn main() -> ExitCode {
    // SAFETY: the handler only stores to an atomic, which is async-signal-safe.
    unsafe {
        signal(SIGTERM, on_term);
    }
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (line, once) = match args.as_slice() {
        [line] => (line.as_str(), false),
        [line, flag] if flag == "--once" => (line.as_str(), true),
        _ => {
            eprintln!("usage: af-line <L> [--once]");
            return ExitCode::from(2);
        }
    };
    let Some(home) = std::env::var_os("HOME").map(PathBuf::from) else {
        eprintln!("af-line {line}: HOME is not set");
        return ExitCode::FAILURE;
    };
    let af_home = std::env::var_os("AF_HOME").map(PathBuf::from).unwrap_or_else(|| home.join("af"));
    let env_file = home.join(".config/agent-factory/env");
    let named = || std::env::current_exe().ok().and_then(|exe| line_runner::version_of(&exe));
    let version = std::env::var("AF_LINE_VERSION").ok().filter(|v| !v.is_empty()).or_else(named);
    match LineRunner::open(line, &af_home, &env_file, version).and_then(|r| r.run(once, &TERM)) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("af-line {line}: {e}");
            ExitCode::FAILURE
        }
    }
}
