//! Acceptance tests for B-55, the controller's side (docs/plan.md#line-g-on-bladerunner14,
//! ADR-0014): the remote runner, a second Strategy beside the Docker runner, for a rig whose
//! `host` is `bladerunner`. The real `controller` binary runs one pass against fakes on its PATH
//! (a fake `gh`, a fake `docker` for the local rigs, real `git` over local bare repositories) and
//! a fake `ssh` that runs the real `af-remote` locally with a fake laptop `docker`, `systemctl`
//! and `systemd-inhibit` (tests/b55_common). The puzzle is B-17's "double the number".
//!
//! Interfaces fixed by these tests (the helper's are in b55_af_remote.rs):
//!
//! * `config/rigs.toml` takes a `host` key. A rig with `host = "bladerunner"` is run by the
//!   remote runner; every other rig runs as before. It needs no `LITELLM_KEY_<NAME>`.
//! * `~/.config/agent-factory/env` holds `AF_REMOTE_KEY` (the path of the private key file,
//!   passed as `ssh -i`) and `AF_REMOTE_HOST` (the address). The process environment holds
//!   neither.
//! * The controller calls `ssh -T -i KEY -o ConnectTimeout=10 -o ServerAliveInterval=N
//!   -o ServerAliveCountMax=M -o BatchMode=yes HOST REQUEST`, with `N * M <= 30`. The requests are
//!   `versions` (at least once, before a run), `run` (the bundle on standard input), `collect NAME`
//!   and `stop`, where NAME is the `seat.json` run name.
//! * `seat.json`: `run` (a name of lowercase letters, digits and dashes), `model` (the rig's
//!   model), `thinking` (the model's `thinking` setting for the `omp` harness, from
//!   `prompts/model/<model>.toml`), `wall_seconds` (`AF_PART_SECONDS`). The bundle's other
//!   members are `prompt.md`, `work/` (the seat's workspace), `puzzle/` (the puzzle directory)
//!   and `layers/append-system-prompt.md` (the harness and model adapters, when there are any).
//! * `collect` returns `work/...` and `times.json`; the controller replaces the seat's workspace
//!   with `work/` and keeps the container's times for the row.
//! * Exit status of `ssh ... run`: 0 the seat ran; 255 with nothing on standard output, `host
//!   unavailable`; 255 after output, `session lost`; 3 `model failed`; 4 `gpu busy`; any other
//!   status, `remote refused`. A `collect` that fails or returns a tar without `work/` is
//!   `collect failed`.
//! * The row of a G seat holds `host` (`bladerunner`), `harness_version` (the `omp=` line of
//!   `versions`), `llama_image` and `model_sha256` (the other two lines), `wall_seconds` (dev's own
//!   wall time, as for every rig) and `container_wall_seconds` (the container's end less its
//!   start, from `times.json`). A dropout's row has `dropout` (the reason) and `verdict` `dropout`,
//!   zero tokens and tool calls, and a null `answer` and `container_wall_seconds`. A row that is
//!   not a dropout has no `dropout`.
//! * After the pass's last G seat, one `stop` request.

mod b55_common;

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use b55_common::*;
use factory_core::{AgreedResult, PuzzleIssue, ResultComment};
use serde_json::{Value, json};

const HASAMI: &str = "hasami-scootersoft";
const DATA: &str = "agent-factory-data";
const FACTORY: &str = "agent-factory";
const HOST: &str = "bladerunner14.test";
const WALL: u64 = 900;

const RIGS_TOML: &str = r#"{
  rigs = {
    rig-a = { harness = "claude-code", model = "claude-opus-5-5", provider = "anthropic" },
    rig-d = { harness = "pi", model = "claude-opus-5-5", provider = "anthropic" },
    rig-g = { harness = "omp", model = "qwen3.6-35b-a3b-mtp", provider = "llama", host = "bladerunner" },
  },
}"#;

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..").canonicalize().unwrap()
}

fn git(dir: &Path, args: &[&str]) -> String {
    let out = Command::new("git")
        .current_dir(dir)
        .args(["-c", "user.name=t", "-c", "user.email=t@t.invalid"])
        .args(args)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .output()
        .expect("git runs");
    assert!(out.status.success(), "git {args:?}: {}", String::from_utf8_lossy(&out.stderr));
    String::from_utf8_lossy(&out.stdout).trim().to_string()
}

fn jstr(s: &str) -> String {
    let mut o = String::from("\"");
    for c in s.chars() {
        match c {
            '"' => o.push_str("\\\""),
            '\\' => o.push_str("\\\\"),
            '\n' => o.push_str("\\n"),
            '\t' => o.push_str("\\t"),
            '\r' => o.push_str("\\r"),
            c => o.push(c),
        }
    }
    o.push('"');
    o
}

fn copy_dir(from: &Path, to: &Path) {
    let st = Command::new("cp").arg("-R").arg(from).arg(to).status().expect("cp runs");
    assert!(st.success(), "cp -R {} {}", from.display(), to.display());
}

struct World {
    root: PathBuf,
    fake: PathBuf,
    home: PathBuf,
    af: PathBuf,
    cwd: PathBuf,
    remotes: PathBuf,
    lap: Laptop,
    key: PathBuf,
}

impl World {
    fn new(name: &str) -> World {
        let root = tmp(name);
        let lap = Laptop::new(&root);
        let fake = lap.f.clone();
        let (home, af, cwd, remotes) = (root.join("devhome"), root.join("af"), root.join("cwd"), root.join("remotes"));
        for d in [&home, &af, &remotes, &fake.join("bin"), &fake.join("gh"), &home.join(".config/agent-factory"), &af.join("config")] {
            fs::create_dir_all(d).unwrap();
        }
        let (f, r) = (fake.display().to_string(), remotes.display().to_string());
        let subs = [("__F__", f.as_str()), ("__REMOTES__", r.as_str())];
        install(&fake.join("bin/gh"), FAKE_GH, &subs);
        install(&fake.join("bin/docker"), FAKE_DEV_DOCKER, &subs);
        lap.install_ssh(&fake.join("bin"));

        // The working directory: the repo's config, prompts, images and docs, with this test's rigs
        // and a model adapter for rig G's model.
        fs::create_dir_all(&cwd).unwrap();
        for d in ["config", "prompts", "images", "docs"] {
            if repo_root().join(d).exists() {
                copy_dir(&repo_root().join(d), &cwd.join(d));
            }
        }
        fs::create_dir_all(cwd.join("config")).unwrap();
        fs::create_dir_all(cwd.join("prompts/model")).unwrap();
        fs::write(cwd.join("config/rigs.toml"), RIGS_TOML).unwrap();
        fs::write(cwd.join("prompts/model/qwen3.6-35b-a3b-mtp.md"), ADAPTER).unwrap();
        fs::write(cwd.join("prompts/model/qwen3.6-35b-a3b-mtp.toml"), "[omp]\nthinking = \"high\"\n").unwrap();
        fs::write(af.join("config/rigs.toml"), RIGS_TOML).unwrap();

        for (repo, files) in [
            (DATA, vec![("2026/day-05/input.txt", "21\n"), ("2026/day-06/input.txt", "21\n")]),
            (FACTORY, vec![("config/rigs.toml", RIGS_TOML)]),
        ] {
            let seed = root.join(format!("seed-{repo}"));
            fs::create_dir_all(&seed).unwrap();
            git(&seed, &["init", "-q", "-b", "main"]);
            for (file, text) in files {
                let p = seed.join(file);
                fs::create_dir_all(p.parent().unwrap()).unwrap();
                fs::write(&p, text).unwrap();
            }
            git(&seed, &["add", "-A"]);
            git(&seed, &["commit", "-q", "-m", "seed"]);
            let bare = remotes.join(format!("{repo}.git"));
            git(&root, &["init", "-q", "--bare", "-b", "main", &bare.display().to_string()]);
            git(&seed, &["push", "-q", &bare.display().to_string(), "main"]);
            fs::create_dir_all(fake.join("gh").join(repo)).unwrap();
        }

        fs::write(
            home.join(".gitconfig"),
            format!(
                "[user]\n\tname = Controller Test\n\temail = controller@test.invalid\n[init]\n\tdefaultBranch = main\n[safe]\n\tdirectory = *\n[url \"{r}/\"]\n\tinsteadOf = git@github.com:scottrfrancis/\n\tinsteadOf = https://github.com/scottrfrancis/\n\tinsteadOf = ssh://git@github.com/scottrfrancis/\n",
                r = remotes.display()
            ),
        )
        .unwrap();
        // Rig G needs no proxy key: its model is local to the laptop.
        let key = root.join("id_dev");
        fs::write(&key, "made-up private key\n").unwrap();
        fs::write(
            home.join(".config/agent-factory/env"),
            format!(
                "LITELLM_KEY_VALIDATOR=key-validator\nLITELLM_KEY_RIG_A=key-rig-a\nLITELLM_KEY_RIG_D=key-rig-d\nAF_REMOTE_KEY={}\nAF_REMOTE_HOST={HOST}\n",
                key.display()
            ),
        )
        .unwrap();
        World { root, fake, home, af, cwd, remotes, lap, key }
    }

    fn issue_dir(&self, n: u64) -> PathBuf {
        self.fake.join("gh").join(DATA).join(n.to_string())
    }

    /// An open puzzle issue from hasami for part 1 of `day`.
    fn puzzle_issue(&self, day: u8, n: u64) {
        let body = PuzzleIssue {
            day,
            part: 1,
            input: format!("2026/day-{day:02}/input.txt"),
            url: format!("https://adventofcode.com/2026/day/{day}"),
            text: PUZZLE_TEXT.into(),
        }
        .render();
        let d = self.issue_dir(n);
        fs::create_dir_all(&d).unwrap();
        let head = format!(
            "{{\"number\":{n},\"title\":{},\"body\":{},\"state\":\"OPEN\",\"author\":{{\"login\":\"{HASAMI}\"}},\"user\":{{\"login\":\"{HASAMI}\"}},\"labels\":[{{\"name\":\"puzzle\"}}],\"url\":\"https://github.com/scottrfrancis/{DATA}/issues/{n}\",\"createdAt\":\"2026-12-08T05:02:30Z\",\"updatedAt\":\"2026-12-08T05:02:30Z\"",
            jstr(&format!("Day {day}, part 1")),
            jstr(&body)
        );
        fs::write(d.join("head"), head).unwrap();
        fs::write(d.join("state"), "OPEN").unwrap();
        fs::write(d.join("labels"), "puzzle").unwrap();
        fs::write(d.join("flat"), "").unwrap();
        fs::write(d.join("nest"), "").unwrap();
    }

    fn results(&self, n: u64) -> Vec<ResultComment> {
        let d = self.issue_dir(n);
        let count = fs::read_to_string(d.join("flat")).unwrap_or_default().lines().count();
        (1..=count)
            .filter_map(|i| {
                let author = fs::read_to_string(d.join(format!("author.{i}"))).ok()?;
                let body = fs::read_to_string(d.join(format!("raw.{i}"))).ok()?;
                ResultComment::parse(author.trim(), &body).ok()
            })
            .collect()
    }

    /// The result comments of issue `n` with their `rigs:` (B-66: an agreed answer is one comment,
    /// whose `rig:` is whichever line printed first).
    fn agreed(&self, n: u64) -> Vec<AgreedResult> {
        let d = self.issue_dir(n);
        let count = fs::read_to_string(d.join("flat")).unwrap_or_default().lines().count();
        (1..=count)
            .filter_map(|i| {
                let author = fs::read_to_string(d.join(format!("author.{i}"))).ok()?;
                let body = fs::read_to_string(d.join(format!("raw.{i}"))).ok()?;
                AgreedResult::parse(author.trim(), &body).ok()
            })
            .collect()
    }

    fn run(&self, extra: &[(&str, &str)]) -> std::process::Output {
        let orig = std::env::var("PATH").unwrap_or_default();
        let (out, err) = (self.root.join("controller.out"), self.root.join("controller.err"));
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_controller"));
        cmd.current_dir(&self.cwd)
            .env_clear()
            .env("PATH", format!("{}:{orig}", self.fake.join("bin").display()))
            .env("HOME", &self.home)
            .env("AF_HOME", &self.af)
            .env("AF_PART_SECONDS", WALL.to_string())
            .env("GH_TOKEN", "leak-gh-token")
            .stdin(Stdio::null())
            .stdout(fs::File::create(&out).unwrap())
            .stderr(fs::File::create(&err).unwrap());
        for (k, v) in extra {
            cmd.env(k, v);
        }
        let mut child = cmd.spawn().expect("the controller binary starts");
        let deadline = Instant::now() + Duration::from_secs(240);
        let status = loop {
            if let Some(s) = child.try_wait().unwrap() {
                break s;
            }
            if Instant::now() > deadline {
                let _ = child.kill();
                panic!("the controller pass did not finish in 240 s");
            }
            std::thread::sleep(Duration::from_millis(100));
        };
        std::process::Output { status, stdout: fs::read(&out).unwrap_or_default(), stderr: fs::read(&err).unwrap_or_default() }
    }

    fn run_ok(&self, extra: &[(&str, &str)]) {
        let out = self.run(extra);
        assert!(
            out.status.success(),
            "the pass failed: {:?}\nstderr: {}\nlog: {}",
            out.status,
            String::from_utf8_lossy(&out.stderr),
            fs::read_to_string(self.af.join("logs/controller.log")).unwrap_or_default()
        );
    }

    fn rows(&self) -> Vec<Value> {
        fs::read_to_string(self.af.join("records/puzzle.jsonl"))
            .unwrap_or_default()
            .lines()
            .filter_map(|l| serde_json::from_str(l).ok())
            .collect()
    }

    /// The solver row of `rig` on the part of issue `n`.
    fn row(&self, rig: &str, n: u64) -> Value {
        self.rows()
            .into_iter()
            .find(|r| r["rig"] == rig && r["issue"] == n && r["role"] == "solver")
            .unwrap_or_else(|| panic!("no row for {rig} on #{n}: {:#?}", self.rows()))
    }

    fn data_bare(&self) -> PathBuf {
        self.remotes.join(format!("{DATA}.git"))
    }

    /// The directory of rig G's run on issue `n`, under `records/`.
    fn g_run_dir(&self, n: u64) -> PathBuf {
        let mut found: Vec<PathBuf> = fs::read_dir(self.af.join("records"))
            .unwrap()
            .flatten()
            .filter(|e| e.file_name().to_string_lossy().contains(&format!("-i{n}-")))
            .map(|e| e.path().join("rig-g"))
            .filter(|p| p.is_dir())
            .collect();
        found.sort();
        found.pop().unwrap_or_else(|| panic!("no run directory of rig-g on #{n}"))
    }

    /// Each call of the fake `ssh`, its arguments.
    fn ssh_calls(&self) -> Vec<Vec<String>> {
        fs::read_to_string(self.fake.join("ssh.log"))
            .unwrap_or_default()
            .lines()
            .map(|l| l.split('\u{1f}').filter(|s| !s.is_empty()).map(String::from).collect())
            .collect()
    }

    /// The request of each call of `ssh`, in order.
    fn requests(&self) -> Vec<String> {
        fs::read_to_string(self.fake.join("ssh-cmds.log")).unwrap_or_default().lines().map(String::from).collect()
    }

    /// The bundles `ssh ... run` received, in order.
    fn bundles(&self) -> Vec<Vec<(String, u8, Vec<u8>)>> {
        let n: usize = fs::read_to_string(self.fake.join("ssh.n")).ok().and_then(|t| t.trim().parse().ok()).unwrap_or(0);
        (1..=n).map(|i| untar(&fs::read(self.fake.join(format!("bundle.{i}.tar"))).unwrap_or_default())).collect()
    }

    fn set_ssh_mode(&self, mode: &str) {
        fs::write(self.fake.join("ssh.mode"), mode).unwrap();
    }
}

/// The option's value in `ssh`'s arguments, whether passed as `-o K=V` or `-oK=V`.
fn ssh_option(args: &[String], key: &str) -> Option<String> {
    let mut i = 0;
    while i < args.len() {
        let a = args[i].as_str();
        let spec = if a == "-o" { args.get(i + 1).map(String::as_str) } else { a.strip_prefix("-o") };
        if let Some(v) = spec.and_then(|s| s.strip_prefix(key)).and_then(|s| s.strip_prefix('=')) {
            return Some(v.to_string());
        }
        i += 1;
    }
    None
}

fn run_name(w: &World, n: u64) -> String {
    let b = &w.bundles()[0];
    let _ = n;
    let seat: Value = serde_json::from_str(&member(b, "seat.json").expect("seat.json")).unwrap();
    seat["run"].as_str().unwrap().to_string()
}

// ---- a seat sent as a bundle, its stream read, its workspace collected ------------------------

#[test]
fn a_g_seat_is_sent_over_ssh_as_a_bundle_with_the_requests_in_order() {
    let w = World::new("bundle");
    w.puzzle_issue(5, 12);
    w.run_ok(&[]);

    let calls = w.ssh_calls();
    assert!(!calls.is_empty(), "rig G is run over ssh");
    for c in &calls {
        assert!(c.iter().any(|a| a == "-T"), "no pty: {c:?}");
        assert_eq!(super_after(c, "-i"), Some(w.key.display().to_string()), "AF_REMOTE_KEY from the env file: {c:?}");
        assert!(c.iter().any(|a| a == HOST), "AF_REMOTE_HOST from the env file: {c:?}");
        assert_eq!(ssh_option(c, "ConnectTimeout").as_deref(), Some("10"), "{c:?}");
        assert_eq!(ssh_option(c, "BatchMode").as_deref(), Some("yes"), "{c:?}");
        let interval: u64 = ssh_option(c, "ServerAliveInterval").expect("ServerAliveInterval").parse().unwrap();
        let count: u64 = ssh_option(c, "ServerAliveCountMax").expect("ServerAliveCountMax").parse().unwrap();
        assert!(interval >= 1 && count >= 1 && interval * count <= 30, "a dropped session is seen within 30 s: {interval} x {count}");
        assert!(!c.iter().any(|a| a.contains("leak-")), "nothing from the controller's environment: {c:?}");
    }

    let name = run_name(&w, 12);
    let requests = w.requests();
    for r in &requests {
        let word = r.split(' ').next().unwrap();
        assert!(["versions", "run", "collect", "stop"].contains(&word), "only the four requests: {requests:?}");
    }
    let collect = format!("collect {name}");
    let count = |what: &str| requests.iter().filter(|r| r.as_str() == what).count();
    assert_eq!(count("run"), 1, "{requests:?}");
    assert_eq!(count(&collect), 1, "{requests:?}");
    assert_eq!(count("stop"), 1, "{requests:?}");
    assert!(count("versions") >= 1, "{requests:?}");
    let at = |what: &str| requests.iter().position(|r| r.as_str() == what).unwrap();
    assert!(at("versions") < at("run") && at("run") < at(&collect) && at(&collect) < at("stop"), "{requests:?}");
}

fn super_after(argv: &[String], flag: &str) -> Option<String> {
    after(argv, flag).map(String::from)
}

#[test]
fn the_bundle_holds_the_workspace_the_puzzle_the_layers_the_prompt_and_a_checked_seat_json() {
    let w = World::new("bundle-members");
    w.puzzle_issue(5, 12);
    w.run_ok(&[]);

    let bundles = w.bundles();
    assert_eq!(bundles.len(), 1, "one `run`");
    let b = &bundles[0];
    let seat: Value = serde_json::from_str(&member(b, "seat.json").expect("seat.json")).unwrap();
    let name = seat["run"].as_str().unwrap();
    assert!(
        !name.is_empty() && !name.starts_with('-') && name.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-'),
        "{name}"
    );
    assert!(name.contains("rig-g"), "the run is named for its seat: {name}");
    assert_eq!(seat["model"], MODEL_ALIAS);
    assert_eq!(seat["thinking"], "high", "the model's `thinking` setting for omp");
    assert_eq!(seat["wall_seconds"], WALL);
    assert_eq!(seat.as_object().unwrap().len(), 4, "the four fields and no more: {seat}");

    let run_dir = w.g_run_dir(12);
    assert_eq!(member(b, "prompt.md"), Some(fs::read_to_string(run_dir.join("prompt.md")).unwrap()), "the seat's prompt");
    assert!(member(b, "work/CLAUDE.md").is_some() && member(b, "work/AGENTS.md").is_some(), "the recipe in the workspace");
    assert_eq!(member(b, "puzzle/puzzle.md").as_deref(), Some(PUZZLE_TEXT));
    assert_eq!(member(b, "puzzle/input.txt").as_deref(), Some("21\n"));
    assert!(member(b, "layers/append-system-prompt.md").is_some_and(|t| t.contains("ADAPTER-G")), "the model adapter");
    for (path, _, data) in b {
        let text = String::from_utf8_lossy(data);
        for secret in ["key-rig-a", "key-validator", "leak-", "LITELLM", "made-up private key"] {
            assert!(!text.contains(secret), "{secret} in {path}");
        }
        assert!(!path.starts_with('/') && !path.split('/').any(|p| p == ".."), "{path}");
    }
}

#[test]
fn the_seats_events_are_read_from_the_stream_into_its_run_directory() {
    let w = World::new("stream");
    w.puzzle_issue(5, 12);
    w.run_ok(&[]);
    let stream = fs::read_to_string(w.g_run_dir(12).join("stream.jsonl")).unwrap();
    assert_eq!(stream, STREAM.join("\n") + "\n", "the helper's standard output, line for line");
    // Dev builds and checks rig G's crate from its work directory, as for every rig; what never
    // happens on dev is G's harness: no container from its image and no omp command.
    let docker = fs::read_to_string(w.fake.join("docker.log")).unwrap_or_default();
    assert!(!docker.lines().any(|l| l.contains("af-puzzle:omp") || l.contains(" omp ")), "rig G's harness never runs on dev: {docker}");
    assert!(!w.fake.join("host-ran").exists());
}

#[test]
fn the_workspace_is_collected_so_the_rigs_crate_is_pushed_and_its_answer_commented_and_the_run_directory_is_deleted() {
    let w = World::new("collect");
    w.puzzle_issue(5, 12);
    w.run_ok(&[]);

    // B-66: the agreed answer is one comment, and rig G's line may or may not be named in it,
    // so rig G's answer is read from its row and its crate from the branch it pushed.
    let agreed = w.agreed(12);
    assert_eq!(agreed.len(), 1, "the agreed answer is one comment: {agreed:?}");
    assert_eq!(agreed[0].result.answer.as_deref(), Some("42"));
    assert_eq!(w.row("rig-g", 12)["answer"], "42", "rig G's answer is its own");
    let branches =
        git(&w.data_bare(), &["for-each-ref", "--format=%(refname:short)", "refs/heads/solve/day-05-part-1-rig-g-i12-*"]);
    assert_eq!(branches.lines().count(), 1, "rig G's crate is pushed: {branches:?}");
    let tree = git(&w.data_bare(), &["ls-tree", "-r", "--name-only", branches.lines().next().unwrap()]);
    assert!(
        tree.lines().any(|p| p.starts_with("2026/rigs/rig-g/day-05/") && p.ends_with("src/main.rs")),
        "the crate the rig left on the laptop is pushed:\n{tree}"
    );
    let ws = fs::read_dir(w.af.join("work")).unwrap().flatten().map(|e| e.path().join("rig-g")).find(|p| p.is_dir()).expect("rig G's workspace");
    assert!(ws.join("solution.sh").is_file() && ws.join("day05/src/main.rs").is_file(), "the workspace is the one collected");
    let runs = w.lap.af_home.join("runs");
    assert!(!runs.exists() || fs::read_dir(&runs).unwrap().next().is_none(), "the laptop's run directory is deleted after the collect");
    assert!(w.results(12).iter().all(|r| r.rig != "rig-g" || r.answer.is_some()));
}

#[test]
fn the_row_records_the_host_the_versions_and_both_wall_times() {
    let w = World::new("row");
    w.puzzle_issue(5, 12);
    w.run_ok(&[]);
    let row = w.row("rig-g", 12);
    assert_eq!(row["host"], "bladerunner");
    assert_eq!(row["harness"], "omp");
    assert_eq!(row["harness_version"], "omp/19.1.1", "from `versions`");
    assert_eq!(row["llama_image"], LLAMA_IMAGE);
    assert_eq!(row["model_sha256"], MODEL_SHA256);
    let container = row["container_wall_seconds"].as_f64().expect("the container's own wall time");
    assert!((container - (CONTAINER_END - CONTAINER_START)).abs() < 0.001, "end less start of the container: {container}");
    let dev = row["wall_seconds"].as_f64().expect("dev's wall time");
    assert!(dev.is_finite() && dev >= 0.0 && dev < 60.0, "dev's own clock, beside the container's: {dev}");
    assert!((dev - container).abs() > 0.5, "the two are measured apart: dev {dev}, container {container}");
    assert!(row.get("dropout").is_none_or(Value::is_null), "{row}");
    let a = w.row("rig-a", 12);
    assert_ne!(a["host"], json!("bladerunner"));
    assert!(a.get("container_wall_seconds").is_none_or(Value::is_null), "only a remote seat has a container wall time");
}

// ---- the model across seats ---------------------------------------------------------------------

#[test]
fn the_model_container_starts_once_for_two_parts_and_is_stopped_after_the_last_seat() {
    let w = World::new("two-parts");
    w.puzzle_issue(5, 12);
    w.puzzle_issue(6, 13);
    w.run_ok(&[]);

    let requests = w.requests();
    assert_eq!(requests.iter().filter(|r| r.as_str() == "run").count(), 2, "{requests:?}");
    assert_eq!(requests.iter().filter(|r| r.starts_with("collect ")).count(), 2, "{requests:?}");
    assert_eq!(requests.iter().filter(|r| r.as_str() == "stop").count(), 1, "one stop, once no seat of rig G remains: {requests:?}");
    assert_eq!(requests.last().map(String::as_str), Some("stop"), "after the last seat: {requests:?}");
    assert_eq!(w.lap.runs_named("af-llama").len(), 1, "the model container starts once for both seats: {:?}", w.lap.calls());
    let stops: Vec<String> = w.lap.file("laptop-stop.log").lines().filter(|l| l.contains("af-llama")).map(String::from).collect();
    assert_eq!(stops.len(), 1, "and stops once: {stops:?}");
    for n in [12, 13] {
        assert!(w.agreed(n).iter().any(|a| a.result.answer.as_deref() == Some("42")), "the answer is commented on #{n}");
        assert_eq!(w.row("rig-g", n)["answer"], "42", "rig-g on #{n}");
    }
}

// ---- the wall limit -------------------------------------------------------------------------------

#[test]
fn at_the_wall_limit_the_ssh_session_ends_and_the_rigs_container_is_killed() {
    let w = World::new("wall");
    w.puzzle_issue(5, 12);
    w.lap.control("hang");
    let started = Instant::now();
    w.run_ok(&[("AF_PART_SECONDS", "4")]);
    assert!(started.elapsed() < Duration::from_secs(100), "the hung seat was ended at its limit");

    let name = run_name(&w, 12);
    let seat: Value = serde_json::from_str(&member(&w.bundles()[0], "seat.json").unwrap()).unwrap();
    assert_eq!(seat["wall_seconds"], 4, "the helper is told the wall limit too");
    assert!(
        super_wait(10, || !w.lap.stops_of(&name).is_empty()),
        "the container {name} is killed once the session ends: {}",
        w.lap.file("laptop-stop.log")
    );
    let row = w.row("rig-g", 12);
    assert!(row["verdict"].as_str().unwrap().contains("WallClock"), "stopped at the wall limit: {row}");
    assert!(row.get("dropout").is_none_or(Value::is_null), "reaching the wall limit is a run, not a dropout: {row}");
    assert!(!w.af.join("STOP").exists());
    assert!(
        w.agreed(12).iter().any(|a| a.result.answer.as_deref() == Some("42") && !a.lines().contains(&"rig-g".to_string())),
        "the other lines are not held up"
    );
}

fn super_wait(secs: u64, f: impl Fn() -> bool) -> bool {
    let deadline = Instant::now() + Duration::from_secs(secs);
    while Instant::now() < deadline {
        if f() {
            return true;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    false
}

// ---- a failure on G's path is a dropout, never a halt ------------------------------------------------

/// A pass in which rig G fails in one way: G's seat is a dropout with `reason`, and the rest of
/// the pass is as if G had not run.
fn dropout(name: &str, reason: &str, setup: impl Fn(&World)) {
    let w = World::new(name);
    w.puzzle_issue(5, 12);
    setup(&w);
    let started = Instant::now();
    w.run_ok(&[]);
    let took = started.elapsed();
    assert!(took < Duration::from_secs(WALL), "no wait beyond G's wall limit: {took:?}");

    let row = w.row("rig-g", 12);
    assert_eq!(row["dropout"], reason, "{row}");
    assert_eq!(row["verdict"], "dropout", "{row}");
    assert_eq!(row["host"], "bladerunner");
    for k in ["tokens_input", "tokens_output", "tokens_cached", "tokens_reasoning", "tool_calls", "test_runs", "failed_builds"] {
        assert_eq!(row[k], 0, "a row without measures: {k} in {row}");
    }
    assert!(row["answer"].is_null(), "{row}");
    assert!(row["container_wall_seconds"].is_null(), "{row}");
    assert!(row["model_seconds"].is_null(), "{row}");

    assert!(!w.af.join("STOP").exists(), "a dropout never writes STOP");
    let results = w.agreed(12);
    // B-59: rig-d prints rig-a's answer (the fake docker makes only rig-b wrong), so the two agree
    // and are commented while G is out. B-66: that is one comment, and either line may be its `rig:`.
    assert!(results.iter().all(|a| !a.lines().contains(&"rig-g".to_string())), "G sent no result: {results:?}");
    assert!(
        results.iter().any(|a| a.result.answer.as_deref() == Some("42") && a.lines().len() >= 2),
        "the other lines finish: {results:?}"
    );
    let a = w.row("rig-a", 12);
    assert!(a.get("dropout").is_none_or(Value::is_null), "{a}");
    assert!(w.rows().iter().any(|r| r["role"] == "validator"), "the validator's row is written");
    let log = fs::read_to_string(w.af.join("logs/controller.log")).unwrap_or_default();
    assert!(log.contains(reason), "the reason is logged: {log}");
}

#[test]
fn a_laptop_that_does_not_answer_is_the_dropout_host_unavailable() {
    dropout("unreachable", "host unavailable", |w| w.set_ssh_mode("unreachable"));
}

#[test]
fn an_ssh_session_that_drops_mid_run_is_the_dropout_session_lost() {
    dropout("drop", "session lost", |w| w.set_ssh_mode("drop"));
}

#[test]
fn an_af_remote_that_refuses_is_the_dropout_remote_refused() {
    dropout("refuse", "remote refused", |w| w.set_ssh_mode("refuse"));
}

#[test]
fn a_model_container_that_does_not_start_is_the_dropout_model_failed() {
    dropout("model-failed", "model failed", |w| w.lap.control("model.fail"));
}

#[test]
fn a_gpu_held_by_the_laptops_own_service_is_the_dropout_gpu_busy() {
    dropout("gpu-busy", "gpu busy", |w| w.lap.control("gpu-busy"));
}

#[test]
fn a_collect_that_fails_is_the_dropout_collect_failed() {
    dropout("collect-failed", "collect failed", |w| w.set_ssh_mode("fail-collect"));
}
