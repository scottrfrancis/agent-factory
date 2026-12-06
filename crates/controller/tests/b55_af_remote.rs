//! Acceptance tests for B-55, the helper (docs/plan.md#line-g-on-bladerunner14, ADR-0014):
//! `af-remote`, the forced command on BladeRunner14's SSH key. It reads one request word from
//! `SSH_ORIGINAL_COMMAND` and takes no free arguments. These tests run the real binary against
//! a fake `docker`, `systemctl` and `systemd-inhibit` on its PATH (tests/b55_common).
//!
//! Interfaces fixed by these tests:
//!
//! * The binary is `af-remote`, a `[[bin]]` of the `controller` crate (so `CARGO_BIN_EXE_af-remote`
//!   exists for the controller's tests too).
//! * Environment: `SSH_ORIGINAL_COMMAND` (the request); `AF_REMOTE_HOME` (its home: the run
//!   directories are `$AF_REMOTE_HOME/runs/<name>/`); `AF_REMOTE_MODEL_FILE` (the model file it
//!   mounts and hashes); `AF_REMOTE_MODEL_WAIT_SECONDS` (how long it waits for the model's health
//!   before it gives up). Nothing else is read from the environment, and the PATH holds `docker`,
//!   `systemctl` and `systemd-inhibit` (called with `--option=value` arguments).
//! * Exit status: 0 done; 2 refused (an unknown request word, a bad `seat.json`, a bad path in the
//!   bundle, a bad name); 3 the model container did not start or never became healthy; 4 the
//!   laptop's own `llama-qwen36` service holds the GPU; 1 any other failure, such as a `collect`
//!   of a run that does not exist. A refusal and a failure print nothing on standard output.
//! * `run`: the bundle is a tar on standard input holding `seat.json`
//!   (`{"run","model","thinking","wall_seconds"}`), `prompt.md`, `work/` (the workspace),
//!   `puzzle/` and `layers/`. They are unpacked into `runs/<run>/work`, `puzzle`, `layers`, and an
//!   `omp` directory holding `agent/models.yml`. The model container is `af-llama` on the
//!   internal network `af-g`, from [`LLAMA_IMAGE`], and the rig container is named `<run>` from
//!   `af-puzzle:omp`. Standard output carries the harness's events, line by line as they come,
//!   and nothing else.
//! * `collect NAME`: a tar on standard output of `work/...` and `times.json`
//!   (`{"started_at","ended_at"}` in seconds since the epoch, the container's own, read from
//!   `docker inspect NAME` as JSON), after which `runs/NAME` is gone.
//! * `stop`: `docker stop af-llama`. `versions`: three lines, `omp=<omp --version>`,
//!   `llama.cpp=<image digest>` and `model_sha256=<SHA-256 of the model file>`.

mod b55_common;

use std::io::{BufRead, BufReader, Write};
use std::process::{Child, Stdio};
use std::sync::mpsc;
use std::time::{Duration, Instant};

use b55_common::*;
use serde_json::Value;

fn laptop(name: &str) -> Laptop {
    Laptop::new(&tmp(name))
}

fn ok(o: &std::process::Output) -> String {
    assert_eq!(o.status.code(), Some(0), "stderr: {}", String::from_utf8_lossy(&o.stderr));
    String::from_utf8_lossy(&o.stdout).into_owned()
}

fn refused(lap: &Laptop, what: &str, request: &str, stdin: &[u8]) {
    let o = lap.run(request, stdin);
    assert_eq!(o.status.code(), Some(2), "{what}: exit status; stderr: {}", String::from_utf8_lossy(&o.stderr));
    assert!(o.stdout.is_empty(), "{what}: a refusal prints nothing on standard output");
    assert!(lap.calls().is_empty(), "{what}: nothing is started: {:?}", lap.calls());
}

// ---- refusals --------------------------------------------------------------------------------

#[test]
fn an_unknown_request_word_or_an_argument_it_does_not_take_is_refused() {
    let lap = laptop("unknown-word");
    for request in [
        "frobnicate", "", "RUN", "shell", "bash -c id", "$(id)", "run --evil", "run extra", "run; id", "run && id", "stop now", "stop; id",
        "versions please", "versions; id", "collect", "collect a b", "collect ../x", "collect /etc/passwd", "collect a;id",
        "collect Run1", "collect a/b", "collect -rf",
    ] {
        refused(&lap, &format!("{request:?}"), request, &bundle("seat-x"));
    }
    assert!(!lap.af_home.join("runs").exists() || std::fs::read_dir(lap.af_home.join("runs")).unwrap().next().is_none(), "no run directory");
}

fn seat(run: &str, model: &str, thinking: &str, wall: &str) -> String {
    format!(r#"{{"run":{run},"model":{model},"thinking":{thinking},"wall_seconds":{wall}}}"#)
}

#[test]
fn a_seat_json_field_that_fails_its_pattern_is_refused() {
    let lap = laptop("bad-seat");
    let (run, model, thinking, wall) = (r#""seat-ok""#, r#""qwen3.6-35b-a3b-mtp""#, r#""high""#, "600");
    // Control: the same shape, all fields good.
    let good = lap.run("run", &bundle_with(&seat(run, model, thinking, wall)));
    ok(&good);

    let lap = laptop("bad-seat-2");
    let mut bad: Vec<(String, String)> = Vec::new();
    for r in [r#""../evil""#, r#""Run""#, r#""a b""#, r#""""#, r#""x;id""#, r#""a/b""#, r#""-x""#, r#""$(id)""#, "5", "null"] {
        bad.push((format!("run {r}"), seat(r, model, thinking, wall)));
    }
    for m in [r#""qwen;id""#, r#""a b""#, r#""""#, r#""$(id)""#, r#""../m""#, "7"] {
        bad.push((format!("model {m}"), seat(run, m, thinking, wall)));
    }
    for t in [r#""high;id""#, r#""""#, r#""HIGH""#, r#""a b""#, r#""$(id)""#, "true"] {
        bad.push((format!("thinking {t}"), seat(run, model, t, wall)));
    }
    for w in [r#""60""#, "-5", "1.5", r#""60; id""#, "null", r#""""#, "[600]"] {
        bad.push((format!("wall_seconds {w}"), seat(run, model, thinking, w)));
    }
    bad.push(("a missing thinking".into(), format!(r#"{{"run":{run},"model":{model},"wall_seconds":{wall}}}"#)));
    bad.push(("a missing run".into(), format!(r#"{{"model":{model},"thinking":{thinking},"wall_seconds":{wall}}}"#)));
    bad.push(("a missing wall_seconds".into(), format!(r#"{{"run":{run},"model":{model},"thinking":{thinking}}}"#)));
    bad.push(("not JSON".into(), "{".into()));
    for (what, seat) in &bad {
        refused(&lap, what, "run", &bundle_with(seat));
    }
}

#[test]
fn a_seat_json_with_an_unknown_field_or_no_seat_json_is_refused() {
    let lap = laptop("seat-shape");
    refused(
        &lap,
        "an extra field",
        "run",
        &bundle_with(&format!(r#"{{"run":"seat-x","model":"{MODEL_ALIAS}","thinking":"high","wall_seconds":600,"cmd":"id"}}"#)),
    );
    let without = tar(&[file("prompt.md", PROMPT), dir("work/"), file("work/CLAUDE.md", RECIPE), dir("puzzle/")]);
    refused(&lap, "no seat.json", "run", &without);
    refused(&lap, "an empty bundle", "run", b"");
}

#[test]
fn a_bundle_path_outside_the_runs_directory_is_refused_and_nothing_is_written_there() {
    let lap = laptop("escape");
    let outside = tmp("escape-outside");
    let abs = outside.join("abs.txt");
    let base = |extra: Vec<Entry>| {
        let mut e = vec![file("seat.json", &seat_json("seat-esc")), file("prompt.md", PROMPT), dir("work/")];
        e.extend(extra);
        tar(&e)
    };
    let cases: Vec<(&str, Vec<u8>)> = vec![
        ("a path with ..", base(vec![file("../escape.txt", "x")])),
        ("a path through ..", base(vec![file("work/../../escape.txt", "x")])),
        ("an absolute path", base(vec![file(&abs.display().to_string(), "x")])),
        ("a file through a link", base(vec![link("work/out", &outside.display().to_string()), file("work/out/pwned.txt", "x")])),
        ("a link to the root", base(vec![link("work/root", "/"), file("work/root/tmp/b55-pwned.txt", "x")])),
    ];
    for (what, bytes) in cases {
        refused(&lap, what, "run", &bytes);
    }
    assert!(!abs.exists(), "the absolute path was not written");
    assert!(!outside.join("pwned.txt").exists(), "nothing was written through the link");
    assert!(!std::path::Path::new("/tmp/b55-pwned.txt").exists());
    for p in ["escape.txt", "runs/escape.txt", "runs/seat-esc/escape.txt"] {
        assert!(!lap.af_home.join(p).exists(), "{p} was not written");
    }
}

// ---- run: the stream --------------------------------------------------------------------------

fn spawn_run(lap: &Laptop, name: &str) -> Child {
    let mut cmd = lap.command("run");
    cmd.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null());
    let mut child = cmd.spawn().expect("af-remote starts");
    let mut input = child.stdin.take().unwrap();
    let bytes = bundle(name);
    std::thread::spawn(move || {
        let _ = input.write_all(&bytes);
    });
    child
}

fn lines_of(child: &mut Child) -> mpsc::Receiver<String> {
    let out = child.stdout.take().unwrap();
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        for l in BufReader::new(out).lines() {
            let Ok(l) = l else { break };
            if tx.send(l).is_err() {
                break;
            }
        }
    });
    rx
}

fn wait_for(child: &mut Child, secs: u64) -> Option<std::process::ExitStatus> {
    let deadline = Instant::now() + Duration::from_secs(secs);
    while Instant::now() < deadline {
        if let Some(s) = child.try_wait().unwrap() {
            return Some(s);
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    None
}

#[test]
fn the_harness_events_are_written_to_standard_output_as_they_come_and_nothing_else_is() {
    let lap = laptop("stream");
    lap.control("hold");
    let mut child = spawn_run(&lap, "seat-stream");
    let rx = lines_of(&mut child);
    let first = rx.recv_timeout(Duration::from_secs(30)).expect("the first event arrives while the run is still going");
    assert_eq!(first, STREAM[0]);
    assert!(child.try_wait().unwrap().is_none(), "the run has not ended: the event was streamed, not buffered");
    assert!(rx.try_recv().is_err(), "nothing but the first event yet");
    lap.control("release");
    let rest: Vec<String> = rx.iter().collect();
    assert_eq!(rest, STREAM[1..], "the other events, in order, and nothing else");
    assert_eq!(wait_for(&mut child, 30).and_then(|s| s.code()), Some(0));
}

// ---- run: the containers ----------------------------------------------------------------------

fn run_ok(lap: &Laptop, name: &str) {
    ok(&lap.run("run", &bundle(name)));
}

#[test]
fn the_internal_network_af_g_is_created_when_it_is_missing_and_left_alone_when_it_is_there() {
    let lap = laptop("network");
    run_ok(&lap, "seat-net");
    let creates: Vec<Vec<String>> = lap.calls().into_iter().filter(|c| c.first().is_some_and(|w| w == "network") && c.get(1).is_some_and(|w| w == "create")).collect();
    assert_eq!(creates.len(), 1, "{:?}", lap.calls());
    assert!(creates[0].iter().any(|a| a == "--internal") && creates[0].last().is_some_and(|a| a == "af-g"), "{:?}", creates[0]);
    let calls = lap.calls();
    let create = calls.iter().position(|c| c.get(1).is_some_and(|w| w == "create")).unwrap();
    let first_run = calls.iter().position(|c| c.first().is_some_and(|w| w == "run")).unwrap();
    assert!(create < first_run, "the network exists before any container joins it");

    let lap = laptop("network-there");
    std::fs::create_dir_all(lap.f.join("laptop")).unwrap();
    std::fs::write(lap.f.join("laptop/net"), "").unwrap();
    run_ok(&lap, "seat-net");
    assert!(!lap.calls().iter().any(|c| c.get(1).is_some_and(|w| w == "create")), "{:?}", lap.calls());
}

#[test]
fn the_model_container_has_the_gpu_a_read_only_model_and_only_the_internal_network() {
    let lap = laptop("model-argv");
    run_ok(&lap, "seat-model");
    let runs = lap.runs_named("af-llama");
    assert_eq!(runs.len(), 1, "{:?}", lap.calls());
    let argv = &runs[0];
    assert!(argv.iter().any(|a| a == "-d"), "detached: {argv:?}");
    assert_eq!(all_after(argv, "--network"), ["af-g"], "the internal network and nothing else: {argv:?}");
    assert_eq!(after(argv, "--gpus"), Some("all"), "{argv:?}");
    let i = argv.iter().position(|a| a == LLAMA_IMAGE).unwrap_or_else(|| panic!("the pinned image {LLAMA_IMAGE} in {argv:?}"));
    for banned in ["-p", "--publish", "-P", "--privileged", "--network=host", "--env", "-e"] {
        assert!(!argv[..i].iter().any(|a| a == banned), "{banned} in {argv:?}");
    }
    let mounts = all_after(argv, "--mount");
    assert_eq!(mounts.len(), 1, "only the model file: {argv:?}");
    assert!(mounts[0].contains(&format!("src={}", lap.model_file.display())), "{}", mounts[0]);
    assert!(mounts[0].ends_with(",readonly") || mounts[0].contains(",readonly,"), "read-only: {}", mounts[0]);
    let flags: Vec<&str> = [
        "--n-cpu-moe", "41", "--flash-attn", "on", "--spec-type", "draft-mtp", "--spec-draft-n-max", "3", "--ctx-size", "131072",
        "--parallel", "1", "--jinja", "--alias", MODEL_ALIAS,
    ]
    .to_vec();
    let tail: Vec<&str> = argv[i + 1..].iter().map(String::as_str).collect();
    assert!(tail.windows(flags.len()).any(|w| w == flags.as_slice()), "the runbook's settings with one slot in {tail:?}");
}

#[test]
fn the_rig_container_has_the_internal_network_the_four_mounts_and_no_key_and_no_gpu() {
    let lap = laptop("rig-argv");
    run_ok(&lap, "seat-rig");
    let runs = lap.runs_named("seat-rig");
    assert_eq!(runs.len(), 1, "{:?}", lap.calls());
    let argv = &runs[0];
    assert!(argv.iter().any(|a| a == "-i"), "stdin stays open for the prompt: {argv:?}");
    assert_eq!(all_after(argv, "--network"), ["af-g"], "{argv:?}");
    let i = argv.iter().position(|a| a == RIG_IMAGE).expect("the rig image");
    for banned in ["-p", "--publish", "-P", "--gpus", "--privileged", "--env", "-e", "--env-file", "--device", "--volume", "-v"] {
        assert!(!argv[..i].iter().any(|a| a == banned), "{banned} in {argv:?}: the rig holds no key and no GPU");
    }
    assert!(!argv.join(" ").contains("docker.sock"), "{argv:?}");
    assert!(has_pair(argv, "--cap-drop", "ALL") && has_pair(argv, "--security-opt", "no-new-privileges"), "{argv:?}");
    assert!(has_pair(argv, "--workdir", "/work"), "{argv:?}");
    let d = lap.run_dir("seat-rig").display().to_string();
    let mut mounts: Vec<&str> = all_after(argv, "--mount");
    mounts.sort();
    let mut want = vec![
        format!("type=bind,src={d}/work,dst=/work"),
        format!("type=bind,src={d}/puzzle,dst=/puzzle,readonly"),
        format!("type=bind,src={d}/layers,dst=/layers,readonly"),
        format!("type=bind,src={d}/omp,dst=/home/rig/.omp"),
    ];
    want.sort();
    assert_eq!(mounts, want.iter().map(String::as_str).collect::<Vec<_>>(), "the workspace and `.omp` writable, the puzzle and the layers read-only");
    let omp = &argv[i + 1..];
    assert_eq!(omp[..3], ["omp", "-p", "--mode"], "{omp:?}");
    assert!(has_pair(omp, "--mode", "json"), "{omp:?}");
    assert!(has_pair(omp, "--model", &format!("llama/{MODEL_ALIAS}")), "{omp:?}");
    assert!(has_pair(omp, "--thinking", "high"), "the seat.json setting: {omp:?}");
    assert!(omp.iter().any(|a| a == "--max-time"), "{omp:?}");
    assert!(has_pair(omp, "--tools", "read,edit,write,bash,grep,glob,todo"), "no web tool: {omp:?}");
    for flag in ["--no-session", "--offline", "--no-extensions", "--no-skills", "--no-rules"] {
        assert!(omp.iter().any(|a| a == flag), "{flag} in {omp:?}");
    }
}

#[test]
fn the_networks_and_containers_start_in_order_network_model_health_rig() {
    let lap = laptop("order");
    run_ok(&lap, "seat-order");
    let calls = lap.calls();
    let at = |f: &dyn Fn(&Vec<String>) -> bool| calls.iter().position(|c| f(c)).unwrap_or_else(|| panic!("a call in {calls:?}"));
    let model = at(&|c| c.first().is_some_and(|w| w == "run") && has_pair(c, "--name", "af-llama"));
    let health = at(&|c| c.first().is_some_and(|w| w == "run") && c.iter().any(|a| a == "curl" || a.ends_with("/health")));
    let rig = at(&|c| c.first().is_some_and(|w| w == "run") && has_pair(c, "--name", "seat-order"));
    assert!(model < health && health < rig, "the rig starts once the model answers on its health check: {calls:?}");
    let h = &calls[health];
    assert!(has_pair(h, "--network", "af-g") && h.iter().any(|a| a == LLAMA_IMAGE), "the health check runs from the model image on af-g: {h:?}");
    assert!(h.iter().any(|a| a.contains("af-llama:8080")), "{h:?}");
}

#[test]
fn the_rig_sees_the_bundles_workspace_puzzle_layers_prompt_and_a_models_yml_in_a_writable_omp() {
    let lap = laptop("rig-sees");
    run_ok(&lap, "seat-sees");
    assert_eq!(lap.file("rig-stdin.seat-sees"), PROMPT, "the prompt on standard input");
    assert_eq!(lap.file("seen-claude.seat-sees"), RECIPE, "the workspace from the bundle");
    let puzzle = lap.file("seen-puzzle.seat-sees");
    assert!(puzzle.lines().any(|l| l == "puzzle.md") && puzzle.lines().any(|l| l == "input.txt"), "{puzzle}");
    assert!(lap.file("seen-layers.seat-sees").lines().any(|l| l == "append-system-prompt.md"));
    assert_eq!(lap.file("omp-writable.seat-sees").trim(), "writable", "omp writes its native addon under ~/.omp");
    let models = lap.file("models.seat-sees.yml");
    assert!(models.contains("af-llama:8080"), "the provider is at the model server's address on af-g:\n{models}");
    assert!(models.contains("llama") && models.contains(MODEL_ALIAS), "{models}");
    // The workspace the rig left is in the run directory until it is collected.
    let main = std::fs::read_to_string(lap.run_dir("seat-sees").join("work/day05/src/main.rs")).unwrap();
    assert_eq!(main, "fn main() {}\n");
}

#[test]
fn each_run_and_the_models_life_are_held_awake_with_systemd_inhibit() {
    let lap = laptop("inhibit");
    run_ok(&lap, "seat-inh");
    let calls: Vec<Vec<String>> = lap
        .file("inhibit.log")
        .lines()
        .map(|l| l.split('\u{1f}').filter(|s| !s.is_empty()).map(String::from).collect())
        .collect();
    assert!(calls.iter().any(|c| c.iter().any(|a| a == "docker") && c.iter().any(|a| a == "seat-inh")), "the rig's run: {calls:?}");
    assert!(calls.iter().any(|c| c.iter().any(|a| a == "docker") && c.iter().any(|a| a == "af-llama")), "the model's life: {calls:?}");
}

// ---- run: the model --------------------------------------------------------------------------

#[test]
fn the_model_starts_once_for_several_seats_and_stops_on_stop() {
    let lap = laptop("model-once");
    run_ok(&lap, "seat-one");
    run_ok(&lap, "seat-two");
    assert_eq!(lap.runs_named("af-llama").len(), 1, "one model container for two seats: {:?}", lap.calls());
    assert_eq!(lap.runs_named("seat-one").len() + lap.runs_named("seat-two").len(), 2);
    assert!(lap.file("laptop-stop.log").is_empty(), "nothing stops the model between seats");

    let o = lap.run("stop", b"");
    assert_eq!(ok(&o), "", "stop prints nothing");
    let stops: Vec<String> = lap.file("laptop-stop.log").lines().filter(|l| l.contains("af-llama")).map(String::from).collect();
    assert_eq!(stops.len(), 1, "{stops:?}");
    assert!(stops[0].starts_with("stop "), "{stops:?}");
    assert!(!lap.f.join("laptop/model").exists(), "the model container is gone");

    // Nothing remains: a second stop is not an error.
    ok(&lap.run("stop", b""));

    // A later seat starts it again.
    run_ok(&lap, "seat-three");
    assert_eq!(lap.runs_named("af-llama").len(), 2, "{:?}", lap.calls());
}

#[test]
fn a_busy_gpu_is_exit_4_with_nothing_started() {
    let lap = laptop("gpu-busy");
    lap.control("gpu-busy");
    let o = lap.run("run", &bundle("seat-busy"));
    assert_eq!(o.status.code(), Some(4), "stderr: {}", String::from_utf8_lossy(&o.stderr));
    assert!(o.stdout.is_empty());
    assert!(lap.runs_named("af-llama").is_empty() && lap.runs_named("seat-busy").is_empty(), "{:?}", lap.calls());
    let ctl = lap.file("systemctl.log");
    assert!(ctl.contains("--user") && ctl.contains("is-active") && ctl.contains("llama-qwen36"), "{ctl}");
}

#[test]
fn a_model_container_that_does_not_start_is_exit_3_and_the_rig_never_starts() {
    let lap = laptop("model-fails");
    lap.control("model.fail");
    let o = lap.run("run", &bundle("seat-nomodel"));
    assert_eq!(o.status.code(), Some(3), "stderr: {}", String::from_utf8_lossy(&o.stderr));
    assert!(o.stdout.is_empty());
    assert!(lap.runs_named("seat-nomodel").is_empty(), "{:?}", lap.calls());
}

#[test]
fn a_model_that_never_becomes_healthy_is_exit_3_within_its_wait_and_is_stopped() {
    let lap = laptop("model-unhealthy");
    lap.control("health.fail");
    let started = Instant::now();
    let o = lap.run("run", &bundle("seat-sick"));
    assert_eq!(o.status.code(), Some(3), "stderr: {}", String::from_utf8_lossy(&o.stderr));
    assert!(started.elapsed() < Duration::from_secs(30), "it gave up after AF_REMOTE_MODEL_WAIT_SECONDS");
    assert!(o.stdout.is_empty());
    assert!(lap.runs_named("seat-sick").is_empty(), "{:?}", lap.calls());
    assert!(!lap.stops_of("af-llama").is_empty(), "the sick model container does not hold the GPU");
}

// ---- run: the session ends ------------------------------------------------------------------------

fn wait_until(secs: u64, f: impl Fn() -> bool) -> bool {
    let deadline = Instant::now() + Duration::from_secs(secs);
    while Instant::now() < deadline {
        if f() {
            return true;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    false
}

#[test]
fn when_the_ssh_session_ends_with_a_hangup_the_rigs_container_is_killed() {
    let lap = laptop("sighup");
    lap.control("hang");
    let mut child = spawn_run(&lap, "seat-hup");
    let rx = lines_of(&mut child);
    assert_eq!(rx.recv_timeout(Duration::from_secs(30)).unwrap(), STREAM[0], "the rig is running");
    assert!(lap.stops_of("seat-hup").is_empty());
    let pid = child.id().to_string();
    assert!(hup(&pid));
    let status = wait_for(&mut child, 20);
    assert!(status.is_some(), "af-remote ends with the session");
    assert!(wait_until(10, || !lap.stops_of("seat-hup").is_empty()), "the rig's container is killed: {}", lap.file("laptop-stop.log"));
}

fn hup(pid: &str) -> bool {
    std::process::Command::new("sh").args(["-c", &format!("kill -HUP {pid}")]).status().is_ok_and(|s| s.success())
}

#[test]
fn when_the_ssh_session_closes_standard_output_the_rigs_container_is_killed() {
    let lap = laptop("epipe");
    lap.control("forever");
    let mut child = spawn_run(&lap, "seat-pipe");
    let out = child.stdout.take().unwrap();
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let mut line = String::new();
        let _ = BufReader::new(out).read_line(&mut line);
        let _ = tx.send(line);
        // The reader is dropped here: the session's end, as the helper sees it.
    });
    let first = rx.recv_timeout(Duration::from_secs(30)).unwrap();
    assert_eq!(first.trim_end(), STREAM[0]);
    let status = wait_for(&mut child, 15);
    assert!(status.is_some(), "af-remote ends once its standard output is gone, well before the rig's own 20 s");
    assert!(!lap.stops_of("seat-pipe").is_empty(), "the rig's container is killed: {}", lap.file("laptop-stop.log"));
}

// ---- collect, versions ---------------------------------------------------------------------------

#[test]
fn collect_writes_the_workspace_and_the_containers_own_times_and_deletes_the_run_directory() {
    let lap = laptop("collect");
    run_ok(&lap, "seat-col");
    assert!(lap.run_dir("seat-col").is_dir());
    let o = lap.run("collect seat-col", b"");
    assert_eq!(o.status.code(), Some(0), "stderr: {}", String::from_utf8_lossy(&o.stderr));
    let members = untar(&o.stdout);
    assert_eq!(member(&members, "work/day05/src/main.rs").as_deref(), Some("fn main() {}\n"), "{:?}", members.iter().map(|m| &m.0).collect::<Vec<_>>());
    assert_eq!(member(&members, "work/CLAUDE.md").as_deref(), Some(RECIPE));
    assert!(member(&members, "work/solution.sh").is_some());
    for (p, _, _) in &members {
        assert!(p == "times.json" || p == "work" || p.starts_with("work/"), "only the workspace and times.json: {p}");
    }
    let times: Value = serde_json::from_str(&member(&members, "times.json").expect("times.json")).unwrap();
    let (s, e) = (times["started_at"].as_f64().unwrap(), times["ended_at"].as_f64().unwrap());
    assert!((s - CONTAINER_START).abs() < 0.001 && (e - CONTAINER_END).abs() < 0.001, "the container's own start and end: {times}");
    assert!(!lap.run_dir("seat-col").exists(), "the run's directory is deleted");

    // A second collect finds nothing: it fails and prints no tar.
    let again = lap.run("collect seat-col", b"");
    assert_eq!(again.status.code(), Some(1), "stderr: {}", String::from_utf8_lossy(&again.stderr));
    assert!(again.stdout.is_empty());
}

#[test]
fn collect_of_a_run_that_never_ran_fails_with_exit_1() {
    let lap = laptop("collect-none");
    let o = lap.run("collect no-such-run", b"");
    assert_eq!(o.status.code(), Some(1));
    assert!(o.stdout.is_empty());
}

#[test]
fn versions_prints_the_omp_version_the_llama_image_digest_and_the_model_files_sha256() {
    let lap = laptop("versions");
    let out = ok(&lap.run("versions", b""));
    let lines: Vec<&str> = out.lines().collect();
    assert_eq!(lines, ["omp=omp/19.1.1".to_string(), format!("llama.cpp={LLAMA_IMAGE}"), format!("model_sha256={MODEL_SHA256}")]);
    assert!(lap.runs_named("af-llama").is_empty(), "versions starts no model: {:?}", lap.calls());
}
