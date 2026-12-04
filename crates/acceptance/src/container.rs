//! The container command the runner uses so that a solution binary never
//! runs on the host: a one-shot container of the toolchain image with no
//! network, an empty environment, no added privileges, a memory limit and a
//! name, so the whole container can be stopped at the time limit.
//!
//! These functions only build argv vectors; the caller runs them.

use std::path::Path;
use std::time::Duration;

/// Where the binary is mounted inside the container, read-only.
pub const CONTAINER_BINARY: &str = "/solution";
/// Where the case directory (holding `input.txt`) is mounted and the working
/// directory.
pub const CONTAINER_CASE_DIR: &str = "/case";
/// The most processes the container may hold.
pub const PIDS_LIMIT: u32 = 256;

/// The argv, program first, that runs `binary` with no arguments on the case
/// in `case_dir` inside a container of `image` named `name`. Memory and swap
/// are both capped at `memory_mb` MiB, and CPU time per process at `limit`
/// rounded up to whole seconds; the caller still stops the container with
/// [`container_stop_command`] at the wall-clock limit. Docker passes no host
/// variables into the container unless asked, and this command asks for none.
pub fn container_command(
    image: &str,
    name: &str,
    binary: &Path,
    case_dir: &Path,
    memory_mb: u64,
    limit: Duration,
) -> Vec<String> {
    let memory = format!("{memory_mb}m");
    let cpu_secs = limit.as_secs() + u64::from(limit.subsec_nanos() > 0);
    let cpu_secs = cpu_secs.max(1);
    vec![
        "docker".into(),
        "run".into(),
        "--rm".into(),
        "--name".into(),
        name.into(),
        "--network".into(),
        "none".into(),
        "--memory".into(),
        memory.clone(),
        "--memory-swap".into(),
        memory,
        "--pids-limit".into(),
        PIDS_LIMIT.to_string(),
        "--ulimit".into(),
        format!("cpu={cpu_secs}:{cpu_secs}"),
        "--cap-drop".into(),
        "ALL".into(),
        "--security-opt".into(),
        "no-new-privileges".into(),
        "--read-only".into(),
        "--tmpfs".into(),
        "/tmp".into(),
        "--mount".into(),
        format!("type=bind,src={},dst={CONTAINER_BINARY},readonly", binary.display()),
        "--mount".into(),
        format!("type=bind,src={},dst={CONTAINER_CASE_DIR}", case_dir.display()),
        "--workdir".into(),
        CONTAINER_CASE_DIR.into(),
        "--entrypoint".into(),
        CONTAINER_BINARY.into(),
        image.into(),
    ]
}

/// The argv that kills the container [`container_command`] named `name`, and
/// with it every process inside, at the time limit.
pub fn container_stop_command(name: &str) -> Vec<String> {
    vec!["docker".into(), "kill".into(), name.into()]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cpu_limit_rounds_up_to_whole_seconds() {
        let limit = Duration::from_millis(1500);
        let c = container_command("i", "n", Path::new("/b"), Path::new("/c"), 1, limit);
        assert!(c.iter().any(|a| a == "cpu=2:2"), "{c:?}");
    }

    #[test]
    fn the_image_comes_last_after_every_option() {
        let limit = Duration::from_secs(1);
        let c = container_command("img", "n", Path::new("/b"), Path::new("/c"), 1, limit);
        assert_eq!(c.last().map(String::as_str), Some("img"));
    }
}
