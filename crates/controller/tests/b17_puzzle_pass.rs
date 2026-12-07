//! Acceptance tests for B-17: the controller program's puzzle pass: puzzle issues, the suite,
//! every rig in `rigs.toml`, results and bounds (docs/plan.md#controller). Standard library plus
//! the workspace crates `factory-core` and `controller`'s own dependencies.
//!
//! These tests run the real `controller` binary (one pass per run) against fakes on its PATH:
//! a fake `gh` (an issue store on disk), a fake `docker` (the "runner": it plays the validator
//! and the solver rigs, builds, and runs solver binaries) and real `git` over local bare
//! repositories that stand in for GitHub. Nothing touches the network or a real Docker.
//!
//! The spec names no interfaces for the program, so this file fixes the ones the fakes depend
//! on. They follow what the build pass already does.
//!
//! Environment of the program: `HOME` (holds `.gitconfig` and
//! `.config/agent-factory/env` with `LITELLM_KEY_<NAME>` for every rig, `<NAME>` the rig name
//! upper-cased with `-` as `_`, and `LITELLM_KEY_VALIDATOR`), `AF_HOME` (state, logs, run
//! records, the `STOP` file), `AF_SOLVER_TOKENS` (a run's token budget, as in B-05's program).
//! The rig list is `config/rigs.toml`, found in the program's working directory (the repo root
//! here) or at `$AF_HOME/config/rigs.toml`; both exist in these tests.
//!
//! `gh`: the program lists issues with `gh issue list --repo OWNER/NAME --label L --state S
//! --json number,title,body,state,author,comments` (author and comment authors are
//! `{"login": ..}` objects, state is `OPEN` or `CLOSED`), reads comments with
//! `gh api --paginate repos/OWNER/NAME/issues/N/comments --jq ...` and posts with
//! `gh issue comment N --repo OWNER/NAME --body-file -`. The puzzle repo is
//! `scottrfrancis/agent-factory-data` (puzzle issues carry the label `puzzle`); the factory repo
//! is `scottrfrancis/agent-factory`. Both are cloned/pushed with `git` over the URL forms
//! `git@github.com:scottrfrancis/NAME.git` or `https://github.com/scottrfrancis/NAME.git`.
//!
//! Layout: the data repo's `main` holds `2026/day-05/input.txt`; the issue's `input:` names it.
//! A rig container gets the workspace at `/work` and the puzzle read-only at `/puzzle`, holding
//! `puzzle.md` (the issue's puzzle text) and `input.txt`. The validator writes its pairs
//! `NN.input` and `NN.expected` to `suite/` in its workspace; the controller adds `bounds.toml`.
//! A solver leaves a cargo workspace whose release binary, built with `cargo build --release
//! --offline` in the toolchain container (a `docker run` with the workspace at `/work`, no
//! network), is the only executable file directly in `target/release/`. Solver binaries run
//! only through `docker run --network none` with the binary at `/solution` and the case at
//! `/case` (holding `input.txt`).
//!
//! The puzzle: "double the number". Examples 3 -> 6 and 10 -> 20, real input 21 -> 42.
//! rig-a is right, rig-b is wrong on every input, rig-c is right on the examples and crashes on
//! the real input; any other rig is right.

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use factory_core::{AgreedResult, PuzzleIssue, ResultComment, RigConfig, SCOTT_ACCOUNT, Verdict};

const HASAMI: &str = "hasami-scootersoft";
const DATA: &str = "agent-factory-data";
const FACTORY: &str = "agent-factory";
const H40: &str = "0123456789abcdef0123456789abcdef01234567";
const H40B: &str = "89abcdef0123456789abcdef0123456789abcdef";
const PUZZLE_TEXT: &str = "Double the number you are given.\n";

static N: AtomicUsize = AtomicUsize::new(0);

// ---- the fakes ----------------------------------------------------------------------------

const FAKE_GH: &str = r##"#!/bin/sh
F=__F__
G=$F/gh
echo "$*" >> $F/gh.log
sub=$1; shift
verb=$1
repo=; state=open; label=; body=; hasbody=0; bodyfile=; path=
prev=
for a in "$@"; do
  case "$prev" in
    --repo|-R) repo=$a;;
    --state|-s) state=$a;;
    --label|-l) label=$a;;
    --body|-b) body=$a; hasbody=1;;
    --body-file|-F) bodyfile=$a;;
  esac
  case "$a" in
    --repo=*) repo=${a#--repo=};;
    repos/*) path=$a;;
  esac
  prev=$a
done
jq=0
for a in "$@"; do case "$a" in --jq|-q|--jq=*) jq=1;; esac; done
n=
for a in "$@"; do case "$a" in ''|*[!0-9]*) ;; *) [ -z "$n" ] && n=$a;; esac; done
repo=${repo##*/}

emit_issue() { d=$G/$1/$2; printf '%s,"comments":[%s]}' "$(cat $d/head)" "$(paste -sd, $d/nest)"; }
issue_list() {
  out=
  for d in $G/$1/*/; do
    [ -f "$d/head" ] || continue
    num=$(basename "$d")
    s=$(cat "$d/state")
    case "$state" in open) [ "$s" = OPEN ] || continue;; closed) [ "$s" = CLOSED ] || continue;; esac
    if [ -n "$label" ]; then grep -qw -- "$label" "$d/labels" || continue; fi
    j=$(emit_issue "$1" "$num")
    out=${out:+$out,}$j
  done
  printf '[%s]\n' "$out"
}
post() {
  d=$G/$1/$2
  [ -d "$d" ] || exit 1
  text=$3
  id=$(( $(wc -l < $d/flat) + 1 ))
  esc=$(printf '%s' "$text" | sed -e 's/\\/\\\\/g' -e 's/"/\\"/g' -e 's/\t/\\t/g' | awk 'NR>1{printf "%s", "\\n"} {printf "%s", $0}')
  printf '%s' "$text" > $d/raw.$id
  echo scottrfrancis > $d/author.$id
  printf '{"id":%s,"author":"scottrfrancis","body":"%s"}\n' "$id" "$esc" >> $d/flat
  printf '{"id":%s,"author":{"login":"scottrfrancis"},"user":{"login":"scottrfrancis"},"body":"%s"}\n' "$id" "$esc" >> $d/nest
}
read_body() {
  if [ "$hasbody" = 1 ]; then printf '%s' "$body"
  elif [ "$bodyfile" = "-" ]; then cat
  elif [ -n "$bodyfile" ]; then cat "$bodyfile"
  else cat; fi
}
case "$sub" in
  issue)
    case "$verb" in
      list) issue_list "$repo";;
      view) emit_issue "$repo" "$n"; echo;;
      comment) post "$repo" "$n" "$(read_body)";;
      *) echo "$*" >> $F/gh-unknown.log; exit 1;;
    esac;;
  api)
    num=$(printf '%s' "$path" | sed -n 's|^repos/[^/]*/\([^/]*\)/issues/\([0-9]*\)/comments.*|\2|p')
    r=$(printf '%s' "$path" | sed -n 's|^repos/[^/]*/\([^/]*\)/issues/[0-9]*/comments.*|\1|p')
    if [ -n "$num" ]; then
      if [ "$jq" = 1 ]; then cat $G/$r/$num/flat
      else printf '[%s]\n' "$(paste -sd, $G/$r/$num/nest)"; fi
    else echo "$*" >> $F/gh-unknown.log; exit 1; fi;;
  repo)
    # gh repo clone OWNER/NAME [DEST]
    shift; name=${1##*/}; dest=$2
    git clone -q "__REMOTES__/$name.git" "${dest:-$name}";;
  *) echo "$*" >> $F/gh-unknown.log; exit 1;;
esac
"##;

const FAKE_DOCKER: &str = r##"#!/bin/sh
F=__F__
echo "$*" >> $F/docker.log
cmd=$1; shift
case "$cmd" in
  kill|stop|rm) echo "$cmd $*" >> $F/docker-stop.log; exit 0;;
  run) ;;
  *) exit 0;;
esac
ws=; sol=; cs=; pz=; key=; nonet=0; prev=
for a in "$@"; do
  case "$a" in
    *dst=/work*) ws=${a#*src=}; ws=${ws%%,*};;
    *dst=/solution*) sol=${a#*src=}; sol=${sol%%,*};;
    *dst=/case*) cs=${a#*src=}; cs=${cs%%,*};;
    *dst=/puzzle*) pz=${a#*src=}; pz=${pz%%,*};;
    *_API_KEY=*) key=${a#*=};;
  esac
  [ "$prev" = "--network" ] && [ "$a" = none ] && nonet=1
  prev=$a
done

# A solver's binary on one case.
if [ -n "$sol" ] && [ -n "$cs" ]; then
  echo "SOLVE nonet=$nonet $*" >> $F/solve.log
  cd "$cs" || exit 125
  FAKE_IN_DOCKER=1 "$sol" < input.txt
  exit $?
fi

# Cargo in the toolchain container.
if [ -z "$key" ] && [ -n "$ws" ]; then
  echo "CARGO nonet=$nonet $*" >> $F/cargo.log
  case " $* " in
    *" build "*|*" run "*)
      [ -f "$ws/solution.sh" ] || exit 101
      mkdir -p "$ws/target/release"
      cp "$ws/solution.sh" "$ws/target/release/day05"
      chmod +x "$ws/target/release/day05";;
  esac
  exit 0
fi

# A rig container: the validator or a solver, by its proxy key.
[ -n "$key" ] && [ -n "$ws" ] || exit 4
mkdir -p $F/prompts
cat > $F/prompts/$key.$$
case "$key" in key-validator) role=validator;; *) role=solver;; esac
echo "RIG $key $role" >> $F/rigs.log
if ! grep -q "Double the number" "$pz/puzzle.md" 2>/dev/null; then echo "NOPUZZLE $key" >> $F/rigs.log; exit 3; fi
printf '%s\n' '{"type":"system","subtype":"init"}'
if [ -f "$F/hang.$key" ]; then
  printf '%s\n' '{"type":"assistant","message":{"id":"m9","content":[],"usage":{"input_tokens":5000000,"output_tokens":1}}}'
  exec sleep 120
fi
printf '%s\n' '{"type":"assistant","message":{"id":"m1","content":[{"type":"tool_use","id":"t1","name":"Bash","input":{"command":"cargo test"}}],"usage":{"input_tokens":5,"output_tokens":5}}}'
if [ "$role" = validator ]; then
  mkdir -p "$ws/suite"
  printf '3\n' > "$ws/suite/01.input"; printf '6\n' > "$ws/suite/01.expected"
  printf '10\n' > "$ws/suite/02.input"; printf '20\n' > "$ws/suite/02.expected"
else
  [ -f "$ws/Cargo.toml" ] || printf '[workspace]\nmembers = ["day05"]\n' > "$ws/Cargo.toml"
  mkdir -p "$ws/day05/src"
  printf '[package]\nname = "day05"\nversion = "0.1.0"\nedition = "2024"\n' > "$ws/day05/Cargo.toml"
  echo 'fn main() {}' > "$ws/day05/src/main.rs"
  printf 'target/\n' > "$ws/.gitignore"
  sol="$ws/solution.sh"
  { echo '#!/bin/sh'; echo '[ -n "$FAKE_IN_DOCKER" ] || echo host >> __F__/host-ran'; } > "$sol"
  case "$key" in
    key-rig-b) echo 'echo 7' >> "$sol";;
    key-rig-c) echo 'read n < input.txt; [ "$n" = 21 ] && exit 1; echo $((n * 2))' >> "$sol";;
    *) echo 'read n < input.txt; echo $((n * 2))' >> "$sol";;
  esac
  chmod +x "$sol"
fi
printf '%s\n' '{"type":"result","subtype":"success"}'
exit 0
"##;

// ---- the world -------------------------------------------------------------------------------

struct World {
    root: PathBuf,
    fake: PathBuf,
    home: PathBuf,
    af: PathBuf,
    remotes: PathBuf,
    seeded: Vec<(String, u64, usize)>,
}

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

fn script(path: &Path, text: &str, f: &Path, remotes: &Path) {
    let text = text.replace("__F__", &f.display().to_string()).replace("__REMOTES__", &remotes.display().to_string());
    fs::write(path, text).unwrap();
    fs::set_permissions(path, fs::Permissions::from_mode(0o755)).unwrap();
}

impl World {
    fn new(name: &str) -> World {
        let root = std::env::temp_dir().join(format!("b17-{}-{}-{name}", std::process::id(), N.fetch_add(1, Ordering::SeqCst)));
        let _ = fs::remove_dir_all(&root);
        let (fake, home, af, remotes) =
            (root.join("fake"), root.join("home"), root.join("af"), root.join("remotes"));
        for d in [&fake, &home, &af, &remotes, &fake.join("bin"), &fake.join("gh"), &home.join(".config/agent-factory"), &af.join("config")] {
            fs::create_dir_all(d).unwrap();
        }
        script(&fake.join("bin/gh"), FAKE_GH, &fake, &remotes);
        script(&fake.join("bin/docker"), FAKE_DOCKER, &fake, &remotes);

        // The two repositories GitHub would hold.
        let rigs_toml = local_rigs(&fs::read_to_string(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/rigs.toml")).unwrap());
        fs::write(af.join("config/rigs.toml"), &rigs_toml).unwrap();
        for (name, file, text) in [
            (DATA, "2026/day-05/input.txt", "21\n"),
            (FACTORY, "config/rigs.toml", rigs_toml.as_str()),
        ] {
            let seed = root.join(format!("seed-{name}"));
            fs::create_dir_all(&seed).unwrap();
            git(&seed, &["init", "-q", "-b", "main"]);
            let p = seed.join(file);
            fs::create_dir_all(p.parent().unwrap()).unwrap();
            fs::write(&p, text).unwrap();
            git(&seed, &["add", "-A"]);
            git(&seed, &["commit", "-q", "-m", "seed"]);
            let bare = remotes.join(format!("{name}.git"));
            git(&root, &["init", "-q", "--bare", "-b", "main", &bare.display().to_string()]);
            git(&seed, &["push", "-q", &bare.display().to_string(), "main"]);
        }

        fs::write(
            home.join(".gitconfig"),
            format!(
                "[user]\n\tname = Controller Test\n\temail = controller@test.invalid\n[init]\n\tdefaultBranch = main\n[safe]\n\tdirectory = *\n[url \"{r}/\"]\n\tinsteadOf = git@github.com:scottrfrancis/\n\tinsteadOf = https://github.com/scottrfrancis/\n\tinsteadOf = ssh://git@github.com/scottrfrancis/\n",
                r = remotes.display()
            ),
        )
        .unwrap();

        let cfg = RigConfig::parse(&rigs_toml).unwrap();
        let mut env = String::from("LITELLM_KEY_VALIDATOR=key-validator\n");
        for r in &cfg.rigs {
            env.push_str(&format!("LITELLM_KEY_{}=key-{}\n", r.name.to_uppercase().replace('-', "_"), r.name));
        }
        fs::write(home.join(".config/agent-factory/env"), env).unwrap();

        let w = World { root, fake, home, af, remotes, seeded: vec![] };
        for repo in [DATA, FACTORY] {
            fs::create_dir_all(w.fake.join("gh").join(repo)).unwrap();
        }
        w
    }

    fn issue_dir(&self, repo: &str, n: u64) -> PathBuf {
        self.fake.join("gh").join(repo).join(n.to_string())
    }

    fn add_issue(&mut self, repo: &str, n: u64, author: &str, state: &str, labels: &str, title: &str, body: &str) {
        let d = self.issue_dir(repo, n);
        fs::create_dir_all(&d).unwrap();
        let lab: Vec<String> = labels.split_whitespace().map(|l| format!("{{\"name\":{}}}", jstr(l))).collect();
        let head = format!(
            "{{\"number\":{n},\"title\":{},\"body\":{},\"state\":\"{state}\",\"author\":{{\"login\":\"{author}\"}},\"user\":{{\"login\":\"{author}\"}},\"labels\":[{}],\"url\":\"https://github.com/scottrfrancis/{repo}/issues/{n}\",\"createdAt\":\"2026-12-05T05:02:30Z\",\"updatedAt\":\"2026-12-05T05:02:30Z\"",
            jstr(title),
            jstr(body),
            lab.join(",")
        );
        fs::write(d.join("head"), head).unwrap();
        fs::write(d.join("state"), state).unwrap();
        fs::write(d.join("labels"), labels).unwrap();
        fs::write(d.join("flat"), "").unwrap();
        fs::write(d.join("nest"), "").unwrap();
        self.seeded.push((repo.to_string(), n, 0));
    }

    fn add_comment(&mut self, repo: &str, n: u64, author: &str, body: &str) {
        let d = self.issue_dir(repo, n);
        let id = fs::read_to_string(d.join("flat")).unwrap().lines().count() + 1;
        let (j, mut flat, mut nest) =
            (jstr(body), fs::read_to_string(d.join("flat")).unwrap(), fs::read_to_string(d.join("nest")).unwrap());
        flat.push_str(&format!("{{\"id\":{id},\"author\":\"{author}\",\"body\":{j}}}\n"));
        nest.push_str(&format!(
            "{{\"id\":{id},\"author\":{{\"login\":\"{author}\"}},\"user\":{{\"login\":\"{author}\"}},\"body\":{j}}}\n"
        ));
        fs::write(d.join("flat"), flat).unwrap();
        fs::write(d.join("nest"), nest).unwrap();
        fs::write(d.join(format!("raw.{id}")), body).unwrap();
        fs::write(d.join(format!("author.{id}")), format!("{author}\n")).unwrap();
        for s in &mut self.seeded {
            if s.0 == repo && s.1 == n {
                s.2 = id;
            }
        }
    }

    /// An open puzzle issue for day 5 part 1 from hasami, number 12.
    fn puzzle_issue(&mut self) {
        let body = PuzzleIssue {
            day: 5,
            part: 1,
            input: "2026/day-05/input.txt".into(),
            url: "https://adventofcode.com/2026/day/5".into(),
            text: PUZZLE_TEXT.into(),
        }
        .render();
        self.add_issue(DATA, 12, HASAMI, "OPEN", "puzzle", "Day 5, part 1", &body);
    }

    /// Every comment on the puzzle issue, oldest first, as (author, body).
    fn comments(&self) -> Vec<(String, String)> {
        let d = self.issue_dir(DATA, 12);
        let n = fs::read_to_string(d.join("flat")).unwrap_or_default().lines().count();
        (1..=n)
            .map(|i| {
                (
                    fs::read_to_string(d.join(format!("author.{i}"))).unwrap().trim().to_string(),
                    fs::read_to_string(d.join(format!("raw.{i}"))).unwrap(),
                )
            })
            .collect()
    }

    /// Result comments the program posted (not the seeded ones).
    fn new_results(&self) -> Vec<ResultComment> {
        let seeded = self.seeded.iter().find(|s| s.0 == DATA && s.1 == 12).map_or(0, |s| s.2);
        self.comments()
            .into_iter()
            .skip(seeded)
            .filter_map(|(a, b)| ResultComment::parse(&a, &b).ok())
            .collect()
    }

    /// Like `new_results`, with each comment's `rigs:` (B-66: an agreed answer is one comment).
    fn new_agreed(&self) -> Vec<AgreedResult> {
        let seeded = self.seeded.iter().find(|s| s.0 == DATA && s.1 == 12).map_or(0, |s| s.2);
        self.comments()
            .into_iter()
            .skip(seeded)
            .filter_map(|(a, b)| AgreedResult::parse(&a, &b).ok())
            .collect()
    }

    fn posted_by_program(&self) -> usize {
        let seeded = self.seeded.iter().find(|s| s.0 == DATA && s.1 == 12).map_or(0, |s| s.2);
        self.comments().len() - seeded
    }

    fn log(&self, name: &str) -> String {
        fs::read_to_string(self.fake.join(name)).unwrap_or_default()
    }

    fn run(&self, extra: &[(&str, &str)]) -> std::process::Output {
        let orig = std::env::var("PATH").unwrap_or_default();
        let out = self.root.join("controller.out");
        let err = self.root.join("controller.err");
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_controller"));
        cmd.current_dir(repo_root())
            .env_clear()
            .env("PATH", format!("{}:{orig}", self.fake.join("bin").display()))
            .env("HOME", &self.home)
            .env("AF_HOME", &self.af)
            // Values that must never reach a container.
            .env("GH_TOKEN", "leak-gh-token")
            .env("GITHUB_TOKEN", "leak-github-token")
            .env("SECRET_SENTINEL", "leak-sentinel-value")
            .env("ANTHROPIC_API_KEY", "leak-anthropic-key")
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
        std::process::Output {
            status,
            stdout: fs::read(&out).unwrap_or_default(),
            stderr: fs::read(&err).unwrap_or_default(),
        }
    }

    fn run_ok(&self, extra: &[(&str, &str)]) {
        let out = self.run(extra);
        assert!(
            out.status.success(),
            "controller failed: {:?}\nstderr: {}\nlog: {}",
            out.status,
            String::from_utf8_lossy(&out.stderr),
            fs::read_to_string(self.af.join("logs/controller.log")).unwrap_or_default()
        );
    }

    fn data_bare(&self) -> PathBuf {
        self.remotes.join(format!("{DATA}.git"))
    }
}

/// The rigs that run on dev: every line of `config/rigs.toml` except a rig with a `host`, which
/// needs B-55's remote runner and its SSH, which these tests do not fake.
fn local_rigs(text: &str) -> String {
    text.lines().filter(|l| !l.contains("host = ")).map(|l| format!("{l}\n")).collect()
}

fn rig_names() -> Vec<String> {
    let text = local_rigs(&fs::read_to_string(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/rigs.toml")).unwrap());
    RigConfig::parse(&text).unwrap().rigs.into_iter().map(|r| r.name).collect()
}

fn is_correct_rig(name: &str) -> bool {
    name != "rig-b" && name != "rig-c"
}

fn rig_starts(w: &World) -> Vec<String> {
    w.log("rigs.log")
        .lines()
        .filter_map(|l| l.strip_prefix("RIG "))
        .map(|l| l.split_whitespace().next().unwrap().to_string())
        .collect()
}

// ---- tests ---------------------------------------------------------------------------------

#[test]
fn every_rig_in_rigs_toml_and_the_validator_start_once_each_with_their_own_key() {
    let mut w = World::new("every-rig");
    w.puzzle_issue();
    w.run_ok(&[]);

    let mut starts = rig_starts(&w);
    starts.sort();
    let mut expected: Vec<String> = rig_names().iter().map(|n| format!("key-{n}")).collect();
    expected.push("key-validator".into());
    expected.sort();
    assert_eq!(starts, expected, "one run for the validator and one per rig, each with its own key");
    assert!(!w.log("rigs.log").contains("NOPUZZLE"), "every rig sees puzzle.md with the issue's text");

    // Each is a fresh one-shot container running its harness headless with streaming output.
    let cfg = RigConfig::parse(&local_rigs(&fs::read_to_string(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/rigs.toml")).unwrap())).unwrap();
    for rig in &cfg.rigs {
        let line = w
            .log("docker.log")
            .lines()
            .find(|l| l.contains(&format!("=key-{}", rig.name)))
            .unwrap_or_else(|| panic!("no container for {}", rig.name))
            .to_string();
        assert!(line.contains("--rm"), "{line}");
        match rig.harness.as_str() {
            "claude-code" => assert!(line.contains("--output-format stream-json") && line.contains("--verbose"), "{line}"),
            "pi" => assert!(line.contains("--mode json"), "{line}"),
            "codex" => assert!(line.contains("exec") && line.contains("--json"), "{line}"),
            h => panic!("unexpected harness {h}"),
        }
        let envs = line.split_whitespace().filter(|t| *t == "-e" || *t == "--env").count();
        assert_eq!(envs, 2, "only the proxy key and base URL: {line}");
    }
}

#[test]
fn nothing_from_the_controllers_environment_or_gh_login_reaches_a_container() {
    let mut w = World::new("no-leak");
    w.puzzle_issue();
    w.run_ok(&[]);
    let docker = w.log("docker.log");
    assert!(!docker.is_empty());
    for bad in ["leak-", "GH_TOKEN", "GITHUB_TOKEN", "docker.sock", ".config/gh", "SECRET_SENTINEL"] {
        assert!(!docker.contains(bad), "{bad} appears in a container command:\n{docker}");
    }
    // The solver binaries ran in containers with no network and no environment.
    let solve = w.log("solve.log");
    assert!(!solve.is_empty(), "the suite ran solver binaries in containers");
    for line in solve.lines() {
        assert!(line.starts_with("SOLVE nonet=1 "), "{line}");
        assert!(!line.contains("--env") && !line.split_whitespace().any(|t| t == "-e"), "{line}");
    }
    assert!(!w.fake.join("host-ran").exists(), "a solver binary ran on the host");
}

#[test]
fn only_a_suite_passing_answer_is_commented_in_the_exact_format_and_its_branch_is_pushed() {
    let mut w = World::new("result");
    w.puzzle_issue();
    w.run_ok(&[]);

    // B-66: the answer all four correct rigs print is one comment naming the lines that agreed
    // when it was written (which line printed first, and how many agreed by then, vary with load).
    let agreed = w.new_agreed();
    assert_eq!(agreed.len(), 1, "one comment for the agreed answer: {agreed:?}");
    let results = w.new_results();
    let correct: Vec<String> = rig_names().into_iter().filter(|n| is_correct_rig(n)).collect();
    let lines = agreed[0].lines();
    assert!(lines.len() >= 2, "at least two lines agree: {lines:?}");
    assert!(
        lines.iter().all(|l| correct.contains(l)),
        "rig-b fails the examples and rig-c fails on the real input: neither is named: {lines:?}"
    );
    assert!(lines.contains(&results[0].rig), "rig: is among the rigs: {lines:?}");
    assert_eq!(w.posted_by_program(), results.len(), "every comment the program posted is a result comment");

    let base = git(&w.data_bare(), &["rev-parse", "main"]);
    for r in &results {
        assert_eq!(r.kind, "puzzle");
        assert_eq!(r.part, Some(1));
        assert_eq!(r.answer.as_deref(), Some("42"));
        assert_eq!(r.base, base, "base is the data repo's main commit the work started from");
        assert!(r.branch.starts_with("solve/"), "{}", r.branch);
        assert!(r.tests.is_none());
        // The exact text, from Scott's account.
        let body = w.comments().into_iter().find(|(_, b)| b.trim_end() == agreed[0].render()).expect("rendered exactly");
        assert_eq!(body.0, SCOTT_ACCOUNT);
        // The branch is pushed and holds the named commit, with the rig's crate.
        let tip = git(&w.data_bare(), &["rev-parse", &format!("refs/heads/{}", r.branch)]);
        assert_eq!(tip, r.commit, "the comment names the pushed branch's commit");
        let tree = git(&w.data_bare(), &["ls-tree", "-r", "--name-only", &r.commit]);
        assert!(tree.lines().any(|p| p.ends_with("src/main.rs")), "the crate is pushed:\n{tree}");
        assert!(tree.lines().any(|p| p.ends_with("2026/day-05/input.txt")), "built on the committed input:\n{tree}");
    }
    // Every agreeing line still has its crate pushed, commented or not.
    let branches = git(&w.data_bare(), &["for-each-ref", "--format=%(refname:short)", "refs/heads/solve/"]);
    for rig in &correct {
        assert!(branches.lines().any(|b| b.contains(rig.as_str())), "{rig}'s crate is pushed:\n{branches}");
    }
}

#[test]
fn run_directories_hold_each_rigs_stream() {
    let mut w = World::new("streams");
    w.puzzle_issue();
    w.run_ok(&[]);
    let mut found = 0;
    let mut stack = vec![w.af.clone()];
    while let Some(d) = stack.pop() {
        for e in fs::read_dir(&d).unwrap().flatten() {
            let p = e.path();
            let Ok(meta) = fs::symlink_metadata(&p) else { continue };
            if meta.is_dir() {
                stack.push(p);
            } else if p.file_name().is_some_and(|n| n == "stream.jsonl")
                && fs::read_to_string(&p).unwrap_or_default().contains("\"type\":\"assistant\"")
            {
                found += 1;
            }
        }
    }
    assert!(found >= rig_names().len() + 1, "a stream for the validator and each rig, found {found}");
}

#[test]
fn a_restart_does_not_comment_the_same_result_twice() {
    let mut w = World::new("restart");
    w.puzzle_issue();
    w.run_ok(&[]);
    let first = w.new_results();
    assert!(!first.is_empty());
    w.run_ok(&[]);
    let second = w.new_results();
    for r in &first {
        let same = second.iter().filter(|s| s.rig == r.rig && s.answer == r.answer).count();
        assert_eq!(same, 1, "{} commented once", r.rig);
    }
    assert_eq!(second.len(), first.len(), "a second pass adds no result while the first awaits a verdict");
}

fn seed_rejection(w: &mut World, rig: &str, answer: &str, result: &str) {
    let r = ResultComment {
        kind: "puzzle".into(),
        part: Some(1),
        rig: rig.into(),
        branch: format!("solve/day-05-{rig}"),
        base: H40.into(),
        commit: H40B.into(),
        answer: Some(answer.into()),
        tests: None,
    };
    w.add_comment(DATA, 12, SCOTT_ACCOUNT, &r.render());
    let v = Verdict { commit: H40B.into(), answer: Some(answer.into()), result: result.into(), wait_seconds: None };
    w.add_comment(DATA, 12, HASAMI, &v.render());
}

#[test]
fn a_rejection_becomes_bounds_that_stop_the_same_answer_being_commented() {
    for result in ["too-high", "too-low", "wrong"] {
        let mut w = World::new(&format!("reject-{result}"));
        w.puzzle_issue();
        seed_rejection(&mut w, "rig-a", "42", result);
        w.run_ok(&[]);
        assert!(rig_starts(&w).contains(&"key-rig-a".to_string()), "the rejection triggers a rerun of rig-a");
        assert!(
            w.new_results().iter().all(|r| r.answer.as_deref() != Some("42")),
            "42 was called {result} and passes no suite now"
        );
        // B-66: the rejection holds the part, and the only comment the program writes is the
        // feedback; the other lines print 42 too, and it is outside the bounds.
        assert_eq!(w.posted_by_program(), 1, "{result}: the feedback is the one comment");
        assert!(w.comments().last().unwrap().1.starts_with("factory-feedback v1"), "{result}: it is the feedback");
    }
}

#[test]
fn a_rejection_that_does_not_rule_out_the_answer_leaves_it_commentable() {
    // 41 was too low, so 42 is still in range.
    let mut w = World::new("reject-41");
    w.puzzle_issue();
    seed_rejection(&mut w, "rig-b", "41", "too-low");
    w.run_ok(&[]);
    // B-66: the hold starts every line again, and two lines agreeing on 42 inside the bounds are
    // commented once, naming the lines that printed it.
    let agreed = w.new_agreed();
    assert_eq!(agreed.len(), 1, "{agreed:?}");
    assert_eq!(agreed[0].result.answer.as_deref(), Some("42"));
    assert!(agreed[0].lines().len() >= 2 && agreed[0].lines().iter().all(|l| is_correct_rig(l)), "{agreed:?}");
}

#[test]
fn a_run_over_its_token_budget_is_stopped_and_the_others_carry_on() {
    let mut w = World::new("budget");
    w.puzzle_issue();
    fs::write(w.fake.join("hang.key-rig-b"), "").unwrap();
    let started = Instant::now();
    w.run_ok(&[("AF_SOLVER_TOKENS", "100")]);
    assert!(started.elapsed() < Duration::from_secs(100), "the runaway run was not stopped");
    let name = w
        .log("docker.log")
        .lines()
        .find(|l| l.contains("=key-rig-b"))
        .and_then(|l| l.split_whitespace().skip_while(|t| *t != "--name").nth(1).map(String::from))
        .expect("rig-b's container has a name");
    assert!(w.log("docker-stop.log").contains(&name), "the whole container {name} is stopped");
    // B-66: the lines that finish agree on 42 and are commented once, whichever printed first.
    assert!(
        w.new_agreed().iter().any(|a| a.result.answer.as_deref() == Some("42") && !a.lines().contains(&"rig-b".to_string())),
        "the others still comment"
    );
}

#[test]
fn closed_issues_and_issues_from_other_accounts_start_nothing() {
    let body = PuzzleIssue {
        day: 5,
        part: 1,
        input: "2026/day-05/input.txt".into(),
        url: "https://adventofcode.com/2026/day/5".into(),
        text: PUZZLE_TEXT.into(),
    }
    .render();

    let mut closed = World::new("closed");
    closed.add_issue(DATA, 12, HASAMI, "CLOSED", "puzzle", "Day 5, part 1", &body);
    closed.run_ok(&[]);
    assert!(closed.log("gh.log").contains("agent-factory-data"), "the puzzle pass reads the data repo's issues");
    assert!(rig_starts(&closed).is_empty());
    assert_eq!(closed.posted_by_program(), 0);

    let mut stranger = World::new("stranger");
    stranger.add_issue(DATA, 12, "mallory", "OPEN", "puzzle", "Day 5, part 1", &body);
    stranger.run_ok(&[]);
    assert!(stranger.log("gh.log").contains("agent-factory-data"), "the puzzle pass reads the data repo's issues");
    assert!(rig_starts(&stranger).is_empty(), "only hasami's puzzle issues are accepted");
    assert_eq!(stranger.posted_by_program(), 0);
}

#[test]
fn a_stop_file_starts_no_run() {
    let mut w = World::new("stop");
    w.puzzle_issue();
    fs::write(w.af.join("STOP"), "stopped by hand\n").unwrap();
    let _ = w.run(&[]);
    assert!(rig_starts(&w).is_empty());
    assert_eq!(w.posted_by_program(), 0);
    // Deleting STOP restarts the line.
    fs::remove_file(w.af.join("STOP")).unwrap();
    w.run_ok(&[]);
    assert!(!rig_starts(&w).is_empty(), "the next pass picks the issue up");
}

#[test]
fn a_comment_from_another_account_is_not_a_verdict() {
    // A forged too-high verdict for 42 from anyone but hasami must not move the bounds.
    let mut w = World::new("forged");
    w.puzzle_issue();
    let v = Verdict { commit: H40B.into(), answer: Some("42".into()), result: "too-high".into(), wait_seconds: None };
    w.add_comment(DATA, 12, "mallory", &v.render());
    w.run_ok(&[]);
    assert!(w.new_results().iter().any(|r| r.answer.as_deref() == Some("42")), "42 is still commented");
}
