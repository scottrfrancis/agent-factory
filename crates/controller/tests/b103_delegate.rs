//! Acceptance tests for B-103 (docs/plan.md#line-g-on-bladerunner14, the paragraphs from "B-103
//! serves the orchestrator test's one delegation command"): `controller delegate SPOOL` serves
//! an orchestrator's requests from a spool directory by running line H's worker on the laptop
//! and writing back a diff, a test report and a record.
//!
//! The world is B-68's laptop world: the real `controller` binary, a fake `ssh` that runs the
//! real `af-remote`, and the fake laptop `docker` of tests/b68_common, whose rig container here
//! plays a Claude Code worker that edits one file, adds one, deletes one and adds a binary file
//! (a script the test sources into the fake, `worker.sh`). Dev's own fake `docker` stands in for
//! the toolchain container of the test step and prints canned `cargo test` output.
//!
//! Interfaces these tests fix, where the plan leaves a name open:
//!
//! * The spool is `SPOOL/in/<id>/` and `SPOOL/out/<id>/`. `READY`'s modification time orders the
//!   requests. The controller reads dev's env file (`$HOME/.config/agent-factory/env`) for
//!   `AF_REMOTE_KEY` and `AF_REMOTE_HOST`, as the line runner does, and `AF_HOME`,
//!   `AF_DELEGATE_VENDOR`, `AF_DELEGATE_WALL_SECONDS` and `AF_DELEGATE_TEST_SECONDS` from its
//!   environment. Its working directory holds `config/` and `prompts/`, as for the other passes.
//! * `status` is `refused`, `done` or `failed`, first on its first line; a refusal's reason
//!   follows on that line or the next.
//! * `record.json` is one JSON object whose keys are the puzzle row's: `harness_version`,
//!   `model`, `wall_seconds`, `model_seconds`, `tokens_input` (uncached), `tokens_cached`,
//!   `tokens_cache_write`, `tokens_output`, `turns`, `tool_calls`, `test_runs`, `failed_builds`,
//!   `status` (how the seat ended, as the puzzle row's counters word it: `Finished`) and, for a
//!   dropout, `dropout` (the reason, as a puzzle row words it: `host unavailable`). `turns` and
//!   `status` may also sit in a `counters` object, as in a puzzle row.
//! * The cargo config the worker is given holds `offline = true` and names `vendor-delegate`.

#![allow(dead_code)]

mod b68_common;

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::time::{Duration, Instant, SystemTime};

use b68_common::*;
use controller::prompts::{Fallbacks, Layers, Role};
use serde_json::{Value, json};

const FAKE_LAPTOP_DOCKER: &str = include_str!("b68_common/fake-laptop-docker.sh");
const HOST: &str = "bladerunner14.test";
const MODEL: &str = "qwen3.6-35b-a3b-mtp";
const LINE: &str = "The repository is at /work. Its CLAUDE.md holds the project's rules.";
const SPEC: &str = "Add a function `shout` to src/lib.rs.\nKeep it short.\n";

/// Dev's fake docker: logs each call; for the toolchain container, notes what the workspace
/// held (the file the worker edited, and a listing) and prints the canned cargo output.
const FAKE_DEV_DOCKER: &str = r#"#!/bin/sh
F=__F__
{ printf '%s\037' "$@"; echo; } >> $F/docker.log
cmd=$1; shift
[ "$cmd" = run ] || exit 0
case " $* " in *" af-toolchain:stage0 "*) ;; *) exit 0;; esac
ws=
for a in "$@"; do
  case "$a" in
    *dst=/work*) ws=${a#*src=}; ws=${ws%%,*};;
    *:/work|*:/work:*) ws=${a%%:/work*};;
  esac
done
n=$(cat $F/test.n 2>/dev/null || echo 0); n=$((n + 1)); echo $n > $F/test.n
[ -f "$ws/src/lib.rs" ] && cat "$ws/src/lib.rs" > $F/test-saw.$n
ls -A "$ws" > $F/test-ls.$n 2>/dev/null
[ -f $F/cargo.out ] && cat $F/cargo.out
exit $(cat $F/cargo.exit 2>/dev/null || echo 0)
"#;

const FAKE_GH: &str = "#!/bin/sh\necho \"$*\" >> __F__/gh.called\nexit 0\n";

/// The worker's changes, run inside the fake laptop docker with `$ws`, `$F` and `$name` set:
/// edit `src/lib.rs`, add `src/new.rs` and a binary `data.bin`, delete `src/gone.rs`, leave
/// junk under `target/` and `.git/`, and note what the workspace held of the vendored crates.
const WORKER: &str = r#"printf 'new lib\n' > "$ws/src/lib.rs"
printf 'brand new\n' > "$ws/src/new.rs"
printf '\000\001\377binary\n' > "$ws/data.bin"
rm -f "$ws/src/gone.rs"
mkdir -p "$ws/target/debug" "$ws/.git"
echo junk > "$ws/target/debug/junk"
echo junk > "$ws/.git/junk"
ls "$ws/vendor-delegate" > $F/seen-vendor.$name 2>&1
cat "$ws/.cargo/config.toml" > $F/seen-cargo.$name 2>&1
"#;

const CARGO_OUT: &str = "running 3 tests\n\
test tests::a ... ok\n\
test tests::b ... FAILED\n\
test tests::c ... ok\n\
\n\
failures:\n\
\n\
failures:\n    tests::b\n\
\n\
test result: FAILED. 2 passed; 1 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s\n\
\n\
running 5 tests\n\
test result: ok. 5 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.01s\n";

fn stream() -> String {
    [
        format!(r#"{{"type":"system","subtype":"init","session_id":"c-1","model":"{MODEL}","claude_code_version":"2.1.99"}}"#),
        r#"{"type":"assistant","message":{"id":"m1","role":"assistant","content":[{"type":"tool_use","id":"t1","name":"Bash","input":{"command":"ls"}}],"usage":{"input_tokens":11,"output_tokens":7}}}"#.into(),
        r#"{"type":"user","message":{"role":"user","content":[{"type":"tool_result","tool_use_id":"t1","content":"src"}]}}"#.into(),
        r#"{"type":"assistant","message":{"id":"m2","role":"assistant","content":[{"type":"text","text":"Done."}],"usage":{"input_tokens":12,"output_tokens":3}}}"#.into(),
        r#"{"type":"result","subtype":"success","duration_api_ms":4500,"usage":{"input_tokens":23,"output_tokens":10,"cache_read_input_tokens":4,"cache_creation_input_tokens":2}}"#.into(),
    ]
    .join("\n")
        + "\n"
}

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..").canonicalize().unwrap()
}

fn copy_dir(from: &Path, to: &Path) {
    let st = Command::new("cp").arg("-R").arg(from).arg(to).status().expect("cp runs");
    assert!(st.success(), "cp -R {} {}", from.display(), to.display());
}

fn bin_file(path: &str, bytes: &[u8]) -> Entry {
    Entry { path: path.into(), kind: Kind::File(bytes.to_vec()) }
}

/// The request's workspace before the worker touches it.
fn base_entries() -> Vec<Entry> {
    vec![
        file("Cargo.toml", "[workspace]\nmembers = []\n"),
        file("CLAUDE.md", "The project's rules.\n"),
        dir("src/"),
        file("src/lib.rs", "old lib\n"),
        file("src/gone.rs", "gone\n"),
        dir("notes/"),
        file("notes/keep.txt", "keep\n"),
    ]
}

/// The files of `base_entries` as a map, which is what the request's workspace holds.
fn base_tree() -> BTreeMap<String, Vec<u8>> {
    let mut m = BTreeMap::new();
    for e in base_entries() {
        if let Kind::File(d) = e.kind {
            m.insert(e.path, d);
        }
    }
    m
}

fn read_tree(root: &Path) -> BTreeMap<String, Vec<u8>> {
    fn walk(root: &Path, dir: &Path, out: &mut BTreeMap<String, Vec<u8>>) {
        for e in fs::read_dir(dir).unwrap().flatten() {
            let p = e.path();
            if p.is_dir() {
                walk(root, &p, out);
            } else {
                out.insert(p.strip_prefix(root).unwrap().to_string_lossy().into_owned(), fs::read(&p).unwrap());
            }
        }
    }
    let mut out = BTreeMap::new();
    walk(root, root, &mut out);
    out
}

/// Every path under `root` whose last component is `name`.
fn find_named(root: &Path, name: &str) -> Vec<PathBuf> {
    let mut found = Vec::new();
    let mut todo = vec![root.to_path_buf()];
    while let Some(d) = todo.pop() {
        let Ok(rd) = fs::read_dir(&d) else { continue };
        for e in rd.flatten() {
            let p = e.path();
            if p.file_name().is_some_and(|n| n == name) {
                found.push(p.clone());
            }
            if p.is_dir() && !p.is_symlink() {
                todo.push(p);
            }
        }
    }
    found
}

struct W {
    root: PathBuf,
    af: PathBuf,
    home: PathBuf,
    cwd: PathBuf,
    spool: PathBuf,
    vendor: PathBuf,
    lap: Laptop,
}

impl W {
    fn new(name: &str) -> W {
        let root = tmp(name);
        let lap = Laptop::new(&root);
        let f = lap.f.display().to_string();
        let subs = [("__F__", f.as_str())];
        // The laptop's docker, with the worker's changes in place of the day-5 crate.
        let marker = "    mkdir -p \"$ws/day05/src\"\n";
        assert!(FAKE_LAPTOP_DOCKER.contains(marker), "the b68 fake docker has the line this test hooks");
        let hooked = FAKE_LAPTOP_DOCKER.replace(
            marker,
            &format!(
                "    if [ -f $F/worker.$name.sh ]; then . $F/worker.$name.sh; elif [ -f $F/worker.sh ]; then . $F/worker.sh; fi\n    if [ -f $F/worker.$name.sh ] || [ -f $F/worker.sh ]; then continue; fi\n{marker}"
            ),
        );
        install(&lap.bin.join("docker"), &hooked, &subs);
        let (home, af, cwd, spool, vendor) =
            (root.join("devhome"), root.join("af"), root.join("cwd"), root.join("spool"), root.join("vendor"));
        let bin = lap.f.join("bin");
        for d in [&home.join(".config/agent-factory"), &af, &cwd, &spool.join("in"), &spool.join("out"), &bin, &vendor] {
            fs::create_dir_all(d).unwrap();
        }
        install(&bin.join("docker"), FAKE_DEV_DOCKER, &subs);
        install(&bin.join("gh"), FAKE_GH, &subs);
        lap.install_ssh(&bin);
        for d in ["config", "prompts"] {
            copy_dir(&repo_root().join(d), &cwd.join(d));
            copy_dir(&repo_root().join(d), &af.join(d));
        }
        let key = root.join("id_dev");
        fs::write(&key, "made-up private key\n").unwrap();
        fs::write(home.join(".config/agent-factory/env"), format!("AF_REMOTE_KEY={}\nAF_REMOTE_HOST={HOST}\n", key.display())).unwrap();
        fs::write(vendor.join("README.vendor"), "the vendor set\n").unwrap();
        fs::create_dir_all(vendor.join("cratea")).unwrap();
        fs::write(vendor.join("cratea/Cargo.toml"), "[package]\nname = \"cratea\"\n").unwrap();
        fs::write(vendor.join("cratea/.cargo-checksum.json"), "{\"files\":{}}\n").unwrap();
        fs::write(lap.f.join("stream.jsonl"), stream()).unwrap();
        fs::write(lap.f.join("worker.sh"), WORKER).unwrap();
        fs::write(lap.f.join("cargo.out"), CARGO_OUT).unwrap();
        fs::write(lap.f.join("cargo.exit"), "101").unwrap();
        W { root, af, home, cwd, spool, vendor, lap }
    }

    /// A request: `spec`, `work.tar` and, unless `ready` is `None`, a `READY` with that
    /// modification time.
    fn put(&self, id: &str, spec: &[u8], work: &[u8], ready: Option<SystemTime>) {
        let d = self.spool.join("in").join(id);
        fs::create_dir_all(&d).unwrap();
        fs::write(d.join("spec.md"), spec).unwrap();
        fs::write(d.join("work.tar"), work).unwrap();
        if let Some(t) = ready {
            let f = fs::OpenOptions::new().create(true).write(true).truncate(true).open(d.join("READY")).unwrap();
            f.set_modified(t).unwrap();
        }
    }

    fn put_ok(&self, id: &str) {
        self.put(id, SPEC.as_bytes(), &tar(&base_entries()), Some(SystemTime::now() - Duration::from_secs(60)));
    }

    fn out(&self, id: &str) -> PathBuf {
        self.spool.join("out").join(id)
    }

    fn status(&self, id: &str) -> String {
        fs::read_to_string(self.out(id).join("status")).unwrap_or_else(|e| panic!("out/{id}/status: {e}")).trim().to_string()
    }

    fn record(&self, id: &str) -> Value {
        let t = fs::read_to_string(self.out(id).join("record.json")).unwrap_or_else(|e| panic!("out/{id}/record.json: {e}"));
        serde_json::from_str(&t).unwrap_or_else(|e| panic!("record.json is JSON: {e}\n{t}"))
    }

    fn run(&self, extra: &[(&str, &str)]) -> Output {
        let orig = std::env::var("PATH").unwrap_or_default();
        let (out, err) = (self.root.join("controller.out"), self.root.join("controller.err"));
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_controller"));
        cmd.current_dir(&self.cwd)
            .arg("delegate")
            .arg(&self.spool)
            .env_clear()
            .env("PATH", format!("{}:{orig}", self.lap.f.join("bin").display()))
            .env("HOME", &self.home)
            .env("AF_HOME", &self.af)
            .env("AF_DELEGATE_VENDOR", &self.vendor)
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
                panic!("controller delegate did not finish in 240 s");
            }
            std::thread::sleep(Duration::from_millis(100));
        };
        Output { status, stdout: fs::read(&out).unwrap_or_default(), stderr: fs::read(&err).unwrap_or_default() }
    }

    fn run_ok(&self, extra: &[(&str, &str)]) {
        let o = self.run(extra);
        assert!(
            o.status.success(),
            "controller delegate failed: {:?}\nstdout: {}\nstderr: {}",
            o.status,
            String::from_utf8_lossy(&o.stdout),
            String::from_utf8_lossy(&o.stderr)
        );
    }

    fn bundles(&self) -> Vec<Vec<(String, u8, Vec<u8>)>> {
        let n: usize = fs::read_to_string(self.lap.f.join("ssh.n")).ok().and_then(|t| t.trim().parse().ok()).unwrap_or(0);
        (1..=n).map(|i| untar(&fs::read(self.lap.f.join(format!("bundle.{i}.tar"))).unwrap_or_default())).collect()
    }

    fn only_bundle(&self) -> Vec<(String, u8, Vec<u8>)> {
        let mut b = self.bundles();
        assert_eq!(b.len(), 1, "one seat ran on the laptop: {:?}", self.requests());
        b.remove(0)
    }

    fn seat(&self) -> Value {
        serde_json::from_str(&member(&self.only_bundle(), "seat.json").expect("seat.json")).unwrap()
    }

    /// The request of each call of `ssh`, in order.
    fn requests(&self) -> Vec<String> {
        fs::read_to_string(self.lap.f.join("ssh-cmds.log")).unwrap_or_default().lines().map(String::from).collect()
    }

    fn ssh_calls(&self) -> usize {
        fs::read_to_string(self.lap.f.join("ssh.log")).unwrap_or_default().lines().count()
    }

    fn dev_docker_calls(&self) -> Vec<Vec<String>> {
        fs::read_to_string(self.lap.f.join("docker.log"))
            .unwrap_or_default()
            .lines()
            .map(|l| l.split('\u{1f}').filter(|s| !s.is_empty()).map(String::from).collect())
            .collect()
    }

    fn assert_refused(&self, id: &str) {
        let s = self.status(id);
        assert!(s.starts_with("refused"), "{id}: status reads refused: {s:?}");
        assert!(s.len() > "refused".len() + 1, "{id}: status gives the reason: {s:?}");
        assert!(self.out(id).join("DONE").exists(), "{id}: DONE is written");
        assert_eq!(self.ssh_calls(), 0, "{id}: no seat ran: {:?}", self.requests());
        assert!(self.bundles().is_empty(), "{id}: no bundle went to the laptop");
        assert!(self.lap.calls().is_empty(), "{id}: nothing ran on the laptop: {:?}", self.lap.calls());
    }
}

/// The record's `key`, at the top or in its `counters`.
fn rec<'a>(r: &'a Value, key: &str) -> &'a Value {
    if r.get(key).is_some() { &r[key] } else { &r["counters"][key] }
}

fn mtime(p: &Path) -> SystemTime {
    fs::metadata(p).and_then(|m| m.modified()).unwrap_or_else(|e| panic!("{}: {e}", p.display()))
}

// ---- a request whose worker edits, adds and deletes -------------------------------------------

#[test]
fn a_workers_edit_add_and_delete_come_back_as_a_diff_that_reproduces_them() {
    let w = W::new("b103-diff");
    w.put_ok("job-1");
    w.run_ok(&[]);

    let patch = fs::read(w.out("job-1").join("diff.patch")).expect("out/job-1/diff.patch");
    assert!(!patch.is_empty(), "the worker changed files, so the diff is not empty");

    // The diff applies at the root of the request's workspace and gives the worker's workspace.
    let applied = w.root.join("applied");
    fs::create_dir_all(&applied).unwrap();
    for (p, d) in base_tree() {
        let at = applied.join(&p);
        fs::create_dir_all(at.parent().unwrap()).unwrap();
        fs::write(at, d).unwrap();
    }
    let patch_path = w.root.join("diff.patch");
    fs::write(&patch_path, &patch).unwrap();
    let o = Command::new("git")
        .current_dir(&applied)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .args(["apply", "--whitespace=nowarn"])
        .arg(&patch_path)
        .output()
        .expect("git runs");
    assert!(o.status.success(), "git apply: {}", String::from_utf8_lossy(&o.stderr));

    let mut want = base_tree();
    want.insert("src/lib.rs".into(), b"new lib\n".to_vec());
    want.insert("src/new.rs".into(), b"brand new\n".to_vec());
    want.insert("data.bin".into(), b"\0\x01\xffbinary\n".to_vec());
    want.remove("src/gone.rs");
    assert_eq!(read_tree(&applied), want, "the patch reproduces the worker's edit, addition, binary addition and deletion");

    // What is not the worker's work stays out.
    let text = String::from_utf8_lossy(&patch);
    for left_out in ["target/", ".git/", "vendor-delegate", ".cargo"] {
        assert!(!text.contains(left_out), "the diff leaves out {left_out}:\n{text}");
    }
}

#[test]
fn tests_txt_has_the_totals_the_failing_names_and_the_last_200_lines_of_the_run() {
    let w = W::new("b103-tests");
    // 250 lines of noise before the cargo output: only the last 200 lines are kept.
    let noise: String = (1..=250).map(|i| format!("noise-{i:03}\n")).collect();
    fs::write(w.lap.f.join("cargo.out"), format!("{noise}{CARGO_OUT}")).unwrap();
    w.put_ok("job-1");
    w.run_ok(&[]);

    let t = fs::read_to_string(w.out("job-1").join("tests.txt")).expect("out/job-1/tests.txt");
    let lines: Vec<&str> = t.lines().collect();
    assert_eq!(lines[0], "passed 7 failed 1", "the first line sums the test result lines: {t}");
    assert!(lines[1].contains("tests::b"), "then the name of each failing test: {t}");
    assert!(!lines[1..].iter().take(1).any(|l| l.contains("tests::a") || l.contains("tests::c")), "only failing tests are named: {t}");
    assert!(t.contains("test result: ok. 5 passed"), "then the output's tail: {t}");
    assert!(t.contains("noise-250"), "the tail runs to the last line: {t}");
    assert!(!t.contains("noise-001") && !t.contains("noise-050"), "and holds no more than the last 200 lines: {t}");
    assert!(t.len() <= 64 * 1024, "at most 64 KiB: {}", t.len());

    // The tests ran on the workspace that came back from the laptop, in the toolchain container.
    let saw = fs::read_to_string(w.lap.f.join("test-saw.1")).expect("the toolchain container saw the workspace");
    assert_eq!(saw, "new lib\n", "the test step ran on the worker's returned workspace");
    let runs: Vec<Vec<String>> = w.dev_docker_calls().into_iter().filter(|c| c.iter().any(|a| a == "af-toolchain:stage0")).collect();
    assert_eq!(runs.len(), 1, "one test run: {:?}", w.dev_docker_calls());
    let argv = &runs[0];
    let at = argv.iter().position(|a| a == "af-toolchain:stage0").unwrap();
    assert_eq!(argv[at + 1..], ["cargo", "test", "--offline", "--workspace", "--no-fail-fast"], "the command: {argv:?}");
    assert!(has_pair(argv, "--network", "none"), "no network: {argv:?}");
    assert!(has_pair(argv, "--memory", "8g") || argv.iter().any(|a| a == "--memory=8g"), "8 GB: {argv:?}");
    assert!(has_pair(argv, "--cpus", "4") || argv.iter().any(|a| a == "--cpus=4"), "4 CPUs: {argv:?}");
}

#[test]
fn record_json_carries_the_streams_tokens_turns_and_how_the_seat_ended() {
    let w = W::new("b103-record");
    w.put_ok("job-1");
    w.run_ok(&[]);
    let r = w.record("job-1");
    assert_eq!(r["harness_version"], "2.1.99", "{r}");
    assert_eq!(r["model"], MODEL, "{r}");
    assert_eq!(r["tokens_input"], 23, "uncached input: {r}");
    assert_eq!(r["tokens_cached"], 4, "{r}");
    assert_eq!(r["tokens_cache_write"], 2, "{r}");
    assert_eq!(r["tokens_output"], 10, "{r}");
    assert_eq!(*rec(&r, "turns"), 2, "two assistant messages: {r}");
    assert_eq!(r["tool_calls"], 1, "{r}");
    assert!(r["test_runs"].is_u64() && r["failed_builds"].is_u64(), "{r}");
    assert_eq!(r["model_seconds"].as_f64(), Some(4.5), "the harness's own model time: {r}");
    assert!(r["wall_seconds"].as_f64().is_some_and(|s| s >= 0.0), "{r}");
    assert_eq!(*rec(&r, "status"), "Finished", "how the seat ended: {r}");
    assert!(r.get("dropout").is_none_or(Value::is_null), "no dropout: {r}");
}

#[test]
fn status_reads_done_and_done_is_written_after_the_other_files() {
    let w = W::new("b103-done");
    w.put_ok("job-1");
    w.run_ok(&[]);
    let out = w.out("job-1");
    assert_eq!(w.status("job-1"), "done");
    let done = out.join("DONE");
    assert!(done.exists(), "DONE is written");
    for f in ["diff.patch", "tests.txt", "record.json", "status"] {
        assert!(out.join(f).exists(), "{f} is written");
        assert!(mtime(&done) >= mtime(&out.join(f)), "DONE is written after {f}");
    }
    // The stream, remote.json and the workspaces stay outside the spool.
    let run_dir = w.af.join("delegate/runs/job-1");
    assert!(run_dir.join(controller::runner::STREAM_FILE).exists(), "the stream stays under AF_HOME/delegate/runs/<id>");
    assert!(run_dir.join(controller::remote::REMOTE_FILE).exists(), "remote.json stays there too");
    let names: Vec<String> = fs::read_dir(&out).unwrap().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect();
    assert!(!names.iter().any(|n| n.contains("stream") || n == "remote.json"), "none of them is in the spool: {names:?}");
}

// ---- the seat sent to the laptop --------------------------------------------------------------

#[test]
fn seat_json_names_claude_code_line_hs_model_and_server_the_run_and_the_wall_limit() {
    let w = W::new("b103-seat");
    w.put_ok("job-1");
    w.run_ok(&[("AF_DELEGATE_WALL_SECONDS", "777")]);
    let seat = w.seat();
    let layers = Layers::load(&[repo_root().join("prompts")], Role::Solver, "claude-code", MODEL, Fallbacks::default());
    assert_eq!(seat["harness"], "claude-code", "{seat}");
    assert_eq!(seat["model"], MODEL, "{seat}");
    assert_eq!(seat["run"], "af-delegate-job-1", "{seat}");
    assert_eq!(seat["wall_seconds"], 777, "{seat}");
    let server = layers.server.clone().expect("line H's model has a [server] table");
    assert_eq!(seat["server"], server, "the model's [server] table goes in seat.json: {seat}");
    assert_eq!(seat["server"]["kind"], "llama", "{seat}");
}

#[test]
fn the_wall_limit_defaults_to_3600_seconds() {
    let w = W::new("b103-wall");
    w.put_ok("job-1");
    w.run_ok(&[]);
    assert_eq!(w.seat()["wall_seconds"], 3600);
}

#[test]
fn the_bundles_prompt_is_the_fixed_line_a_blank_line_and_the_spec_with_no_puzzle() {
    let w = W::new("b103-prompt");
    w.put_ok("job-1");
    w.run_ok(&[]);
    let b = w.only_bundle();
    assert_eq!(member(&b, "prompt.md").expect("prompt.md"), format!("{LINE}\n\n{SPEC}"));
    let in_puzzle: Vec<&str> = b.iter().map(|(p, _, _)| p.as_str()).filter(|p| p.starts_with("puzzle/") && p.len() > "puzzle/".len()).collect();
    assert!(in_puzzle.is_empty(), "the puzzle directory is empty: {in_puzzle:?}");
    assert!(b.iter().any(|(p, f, _)| p.trim_end_matches('/') == "puzzle" && *f == b'5'), "but it is there");
    // The workspace is the request's.
    assert_eq!(member(&b, "work/CLAUDE.md").as_deref(), Some("The project's rules.\n"));
    assert_eq!(member(&b, "work/src/lib.rs").as_deref(), Some("old lib\n"));
    assert_eq!(member(&b, "work/src/gone.rs").as_deref(), Some("gone\n"));
}

#[test]
fn the_bundles_layers_are_line_hs_harness_and_model_adapters() {
    let w = W::new("b103-layers");
    w.put_ok("job-1");
    w.run_ok(&[]);
    let layers = Layers::load(&[repo_root().join("prompts")], Role::Solver, "claude-code", MODEL, Fallbacks::default());
    let want = layers.appended().expect("line H has adapters");
    let b = w.only_bundle();
    assert_eq!(member(&b, "layers/append-system-prompt.md").expect("layers/append-system-prompt.md"), want);
    // Only the adapters: no recipe rides along.
    let recipe = fs::read_to_string(repo_root().join("prompts/recipe/build.md")).unwrap_or_default();
    if !recipe.trim().is_empty() {
        assert!(member(&b, "layers/recipe.md").is_none(), "no recipe in the layers: {:?}", b.iter().map(|m| &m.0).collect::<Vec<_>>());
    }
}

#[test]
fn the_vendored_crates_and_cargo_config_ride_in_the_bundle_and_stay_out_of_the_diff() {
    let w = W::new("b103-vendor");
    w.put_ok("job-1");
    w.run_ok(&[]);
    let b = w.only_bundle();
    assert_eq!(member(&b, "work/vendor-delegate/cratea/Cargo.toml").as_deref(), Some("[package]\nname = \"cratea\"\n"), "the vendored crates are in the workspace");
    assert_eq!(member(&b, "work/vendor-delegate/README.vendor").as_deref(), Some("the vendor set\n"));
    let cargo = member(&b, "work/.cargo/config.toml").expect("work/.cargo/config.toml");
    assert!(cargo.contains("crates-io") && cargo.contains("replace-with") && cargo.contains("vendor-delegate"), "{cargo}");
    assert!(cargo.contains("offline = true"), "cargo is set offline: {cargo}");
    // The worker saw them.
    let seen = fs::read_to_string(w.lap.f.join("seen-vendor.af-delegate-job-1")).unwrap();
    assert!(seen.contains("cratea"), "the worker's workspace held the crates: {seen}");
    // And the diff holds none of it, though the worker's workspace came back with them.
    let patch = fs::read_to_string(w.out("job-1").join("diff.patch")).expect("diff.patch");
    assert!(!patch.is_empty() && !patch.contains("vendor-delegate") && !patch.contains(".cargo") && !patch.contains("cratea"), "{patch}");
    assert_eq!(w.status("job-1"), "done");
}

// ---- refusals -----------------------------------------------------------------------------------

#[test]
fn a_bad_id_is_refused_with_no_seat_run() {
    for id in ["Bad_Id", &"a".repeat(41)] {
        let w = W::new("b103-badid");
        w.put(id, SPEC.as_bytes(), &tar(&base_entries()), Some(SystemTime::now()));
        w.run_ok(&[]);
        w.assert_refused(id);
    }
}

#[test]
fn an_id_of_40_characters_is_served() {
    let w = W::new("b103-id40");
    let id = format!("a-{}", "0".repeat(38));
    assert_eq!(id.len(), 40);
    w.put_ok(&id);
    w.run_ok(&[]);
    assert_eq!(w.status(&id), "done");
}

#[test]
fn a_spec_over_64_kib_is_refused_and_one_of_64_kib_is_served() {
    let w = W::new("b103-bigspec");
    w.put("big", &vec![b'x'; 65 * 1024], &tar(&base_entries()), Some(SystemTime::now()));
    w.run_ok(&[]);
    w.assert_refused("big");

    let w = W::new("b103-fullspec");
    w.put("full", &vec![b'x'; 64 * 1024], &tar(&base_entries()), Some(SystemTime::now()));
    w.run_ok(&[]);
    assert_eq!(w.status("full"), "done", "64 KiB is within the limit");
}

#[test]
fn a_spec_that_is_not_utf8_is_refused() {
    let w = W::new("b103-utf8");
    w.put("bad", b"caf\xe9 \xff\xfe\n", &tar(&base_entries()), Some(SystemTime::now()));
    w.run_ok(&[]);
    w.assert_refused("bad");
}

#[test]
fn a_tar_with_a_dot_dot_component_is_refused_and_writes_nothing_outside_the_workspace() {
    let w = W::new("b103-dotdot");
    let mut entries = base_entries();
    entries.push(file("../escape-b103.txt", "escaped\n"));
    w.put("evil", SPEC.as_bytes(), &tar(&entries), Some(SystemTime::now()));
    w.run_ok(&[]);
    w.assert_refused("evil");
    assert!(find_named(&w.root, "escape-b103.txt").is_empty(), "{:?}", find_named(&w.root, "escape-b103.txt"));
}

#[test]
fn a_tar_with_an_absolute_path_is_refused() {
    let w = W::new("b103-abs");
    let mut entries = base_entries();
    entries.push(file("/tmp/escape-b103-abs.txt", "escaped\n"));
    w.put("evil", SPEC.as_bytes(), &tar(&entries), Some(SystemTime::now()));
    w.run_ok(&[]);
    w.assert_refused("evil");
    assert!(!Path::new("/tmp/escape-b103-abs.txt").exists(), "nothing was written at the absolute path");
}

#[test]
fn a_tar_with_a_symlink_is_refused() {
    let w = W::new("b103-link");
    let mut entries = base_entries();
    entries.push(link("src/outside", "/etc"));
    w.put("evil", SPEC.as_bytes(), &tar(&entries), Some(SystemTime::now()));
    w.run_ok(&[]);
    w.assert_refused("evil");
}

#[test]
fn a_workspace_that_already_holds_a_cargo_config_is_refused() {
    let w = W::new("b103-cargocfg");
    let mut entries = base_entries();
    entries.push(dir(".cargo/"));
    entries.push(file(".cargo/config.toml", "[build]\ntarget-dir = \"elsewhere\"\n"));
    w.put("evil", SPEC.as_bytes(), &tar(&entries), Some(SystemTime::now()));
    w.run_ok(&[]);
    w.assert_refused("evil");
}

// ---- what is taken, what is left, and in what order -------------------------------------------

#[test]
fn a_request_without_ready_is_left_alone() {
    let w = W::new("b103-noready");
    w.put("unfinished", SPEC.as_bytes(), &tar(&base_entries()), None);
    w.put_ok("ready-1");
    w.run_ok(&[]);
    assert_eq!(w.status("ready-1"), "done", "the ready request is served");
    assert!(!w.out("unfinished").exists(), "the request without READY has no out/ directory");
    assert_eq!(w.seat()["run"], "af-delegate-ready-1", "only the ready request ran");
    assert!(w.spool.join("in/unfinished/work.tar").exists(), "and its files are untouched");
}

#[test]
fn a_request_whose_out_directory_exists_is_skipped() {
    let w = W::new("b103-skip");
    w.put_ok("taken");
    fs::create_dir_all(w.out("taken")).unwrap();
    fs::write(w.out("taken").join("marker"), "mine\n").unwrap();
    w.put_ok("fresh");
    w.run_ok(&[]);
    assert_eq!(w.status("fresh"), "done");
    assert_eq!(w.seat()["run"], "af-delegate-fresh", "only the fresh request ran");
    let names: Vec<String> = fs::read_dir(w.out("taken")).unwrap().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect();
    assert_eq!(names, ["marker"], "the earlier answer is left as it was");
}

#[test]
fn two_requests_run_one_after_the_other_oldest_ready_first() {
    let w = W::new("b103-order");
    let now = SystemTime::now();
    // The older request has the id that sorts last, so id order and age order differ.
    w.put("zz-old", SPEC.as_bytes(), &tar(&base_entries()), Some(now - Duration::from_secs(120)));
    w.put("aa-new", SPEC.as_bytes(), &tar(&base_entries()), Some(now - Duration::from_secs(30)));
    w.run_ok(&[]);
    assert_eq!((w.status("zz-old").as_str(), w.status("aa-new").as_str()), ("done", "done"));
    let runs: Vec<String> = w
        .bundles()
        .iter()
        .map(|b| serde_json::from_str::<Value>(&member(b, "seat.json").unwrap()).unwrap()["run"].as_str().unwrap().to_string())
        .collect();
    assert_eq!(runs, ["af-delegate-zz-old", "af-delegate-aa-new"], "oldest READY first");
    let seq: Vec<String> = w.requests().into_iter().filter(|r| r == "run" || r.starts_with("collect ")).collect();
    assert_eq!(
        seq,
        ["run", "collect af-delegate-zz-old", "run", "collect af-delegate-aa-new"],
        "the second seat starts after the first's workspace is back"
    );
}

#[test]
fn stop_takes_nothing_and_the_request_waits_for_the_next_pass() {
    let w = W::new("b103-stop");
    w.put_ok("job-1");
    fs::write(w.af.join("STOP"), "stopped for the test\n").unwrap();
    let _ = w.run(&[]);
    assert!(!w.out("job-1").exists(), "nothing was taken while STOP exists");
    assert_eq!(w.ssh_calls(), 0, "no seat ran");
    assert!(w.spool.join("in/job-1/READY").exists());
    // With STOP gone the same request is served.
    fs::remove_file(w.af.join("STOP")).unwrap();
    w.run_ok(&[]);
    assert_eq!(w.status("job-1"), "done");
}

// ---- a worker that drops out ------------------------------------------------------------------

#[test]
fn a_worker_that_drops_out_gives_done_with_the_dropout_in_the_record_and_an_empty_diff() {
    let w = W::new("b103-dropout");
    fs::write(w.lap.f.join("ssh.mode"), "unreachable").unwrap();
    w.put_ok("job-1");
    w.run_ok(&[]);
    assert_eq!(w.status("job-1"), "done", "the seat ran as far as it could, so the request is done");
    let r = w.record("job-1");
    assert_eq!(r["dropout"], "host unavailable", "{r}");
    let patch = fs::read(w.out("job-1").join("diff.patch")).expect("diff.patch is written");
    assert!(patch.is_empty(), "no workspace came back, so nothing changed: {}", String::from_utf8_lossy(&patch));
    assert!(w.out("job-1").join("DONE").exists());
}

// ---- nothing reaches the factory ------------------------------------------------------------

#[test]
fn nothing_from_a_delegated_run_reaches_the_records_the_gate_or_the_issue_thread() {
    let w = W::new("b103-isolation");
    w.put_ok("job-1");
    w.run_ok(&[]);
    assert_eq!(w.status("job-1"), "done", "the request was served");
    let puzzle = fs::read_to_string(w.af.join("records/puzzle.jsonl")).unwrap_or_default();
    assert!(puzzle.trim().is_empty(), "records/puzzle.jsonl is untouched: {puzzle}");
    assert!(!w.lap.f.join("gh.called").exists(), "gh was never called: {}", fs::read_to_string(w.lap.f.join("gh.called")).unwrap_or_default());
    assert!(w.af.join("delegate/runs/job-1").is_dir(), "the run's files are under AF_HOME/delegate/runs/<id>");
}
