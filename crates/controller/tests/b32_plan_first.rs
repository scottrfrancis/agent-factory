//! Acceptance tests for B-32 (docs/plan.md#task-contract, #record): the task contract asks for a
//! design and plan in `PLAN.md` first, with the principle, its category and the cues, then
//! red-green construction and a self-test, in that order; the controller marks a run plan-first
//! when its stream writes `PLAN.md` before any `.rs` file; the record keeps whether the crate
//! holds a `PLAN.md` with a `Self-test` section and each rig's `principle` and `category`; and
//! `PLAN.md` is pushed with the crate. Standard library, `factory-core`, `serde_json` and
//! `controller`'s own constant, with the fakes of B-29: the real `controller` binary runs a pass
//! against a fake `gh` and `docker` on its PATH and real `git` over local bare repositories.
//!
//! The spec names no field names for the record, so these tests fix them. Every solver row the
//! controller writes (`$AF_HOME/records/puzzle.jsonl`, and the row committed under
//! `2026/records/*.jsonl` on a pushed solver branch) has:
//! - `"plan_first": true|false`;
//! - `"plan_present": true|false`, whether the crate holds a `PLAN.md`;
//! - `"plan_self_test": true|false`, whether that `PLAN.md` has a `Self-test` heading
//!   (false without a `PLAN.md`);
//! - `"plan_front_matter": "present"|"missing"`, when the crate holds a `PLAN.md`;
//! - `"principle"` and `"category"`: strings copied from the front matter, `null` when it is
//!   missing. A category outside the contract's list is recorded as `"other"`, and the rig's own
//!   word is kept in `"category_own"`.
//!
//! A fake rig's `PLAN.md` is what the test puts in `$F/plan.<key>`; the fake docker writes it to
//! the workspace root. Part 2's `principle_part2` and `category_part2` are not covered here,
//! since the fakes start no part 2.

#![allow(dead_code)]

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use factory_core::{PuzzleIssue, ResultComment, RigConfig, SCOTT_ACCOUNT, Verdict};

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
# The contracts as the rig sees them in its workspace.
mkdir -p $F/contracts
for f in CLAUDE.md AGENTS.md; do
  [ -f "$ws/$f" ] && cp "$ws/$f" "$F/contracts/$key.$f"
done
printf '%s\n' '{"type":"system","subtype":"init"}'
if [ -f "$F/stream.$key" ]; then
  cat "$F/stream.$key"
else
  printf '%s\n' '{"type":"assistant","message":{"id":"m1","content":[{"type":"tool_use","id":"t1","name":"Bash","input":{"command":"cargo test"}}],"usage":{"input_tokens":5,"output_tokens":5}}}'
fi
if [ "$role" = validator ]; then
  mkdir -p "$ws/suite"
  if [ -d "$F/suite" ]; then
    cp "$F/suite/"* "$ws/suite/" 2>/dev/null
  else
    printf '3\n' > "$ws/suite/01.input"; printf '6\n' > "$ws/suite/01.expected"
    printf '10\n' > "$ws/suite/02.input"; printf '20\n' > "$ws/suite/02.expected"
  fi
else
  [ -f "$ws/Cargo.toml" ] || printf '[workspace]\nmembers = ["day05"]\n' > "$ws/Cargo.toml"
  mkdir -p "$ws/day05/src"
  printf '[package]\nname = "day05"\nversion = "0.1.0"\nedition = "2024"\n' > "$ws/day05/Cargo.toml"
  echo 'fn main() {}' > "$ws/day05/src/main.rs"
  printf 'target/\n' > "$ws/.gitignore"
  [ -f "$F/plan.$key" ] && cp "$F/plan.$key" "$ws/PLAN.md"
  sol="$ws/solution.sh"
  { echo '#!/bin/sh'; echo '[ -n "$FAKE_IN_DOCKER" ] || echo host >> __F__/host-ran'; } > "$sol"
  if [ -f "$F/sol.$key" ]; then cat "$F/sol.$key" >> "$sol"
  else echo 'read n < input.txt; echo $((n * 2))' >> "$sol"; fi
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

/// Furnishes `$AF_HOME` with copies of what the controller reads relative to its working
/// directory: the prompts, the proxy's price list and the puzzle image's Dockerfile. The tests run
/// the controller from `$AF_HOME`, as B-78's do, so it reads the fixture `config/rigs.toml` there
/// and never the repo's live one, which may name graph lines (B-65: a change to the live file
/// breaks no test but `b65_live_config`).
fn furnish(af: &Path) {
    let repo = repo_root();
    copy_tree(&repo.join("prompts"), &af.join("prompts"));
    fs::copy(repo.join("config/litellm.yaml"), af.join("config/litellm.yaml")).unwrap();
    fs::create_dir_all(af.join("images/puzzle")).unwrap();
    fs::copy(repo.join("images/puzzle/Dockerfile"), af.join("images/puzzle/Dockerfile")).unwrap();
}

fn copy_tree(from: &Path, to: &Path) {
    fs::create_dir_all(to).unwrap();
    for e in fs::read_dir(from).unwrap().flatten() {
        let (src, dest) = (e.path(), to.join(e.file_name()));
        if e.file_type().unwrap().is_dir() {
            copy_tree(&src, &dest);
        } else {
            fs::copy(&src, &dest).unwrap();
        }
    }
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
        let root = std::env::temp_dir().join(format!("b32-{}-{}-{name}", std::process::id(), N.fetch_add(1, Ordering::SeqCst)));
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
        furnish(&af);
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
        cmd.current_dir(&self.af)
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


fn rig_starts(w: &World) -> Vec<String> {
    w.log("rigs.log")
        .lines()
        .filter_map(|l| l.strip_prefix("RIG "))
        .map(|l| l.split_whitespace().next().unwrap().to_string())
        .collect()
}


// ---- helpers --------------------------------------------------------------------------------

/// Right on every input.
const DOUBLE: &str = "read n < input.txt; echo $((n * 2))";
/// Prints 42 on the real input and 7 on every example: it fails both examples.
const WRONG_ON_EXAMPLES_42: &str = "read n < input.txt; if [ \"$n\" = 21 ]; then echo 42; else echo 7; fi";
/// Right on the examples, crashes on the real input.
const CRASH_ON_REAL: &str = "read n < input.txt; [ \"$n\" = 21 ] && exit 1; echo $((n * 2))";

fn behave(w: &World, rig: &str, body: &str) {
    fs::write(w.fake.join(format!("sol.key-{rig}")), format!("{body}\n")).unwrap();
}

fn constant(w: &World, rig: &str, answer: &str) {
    behave(w, rig, &format!("echo {answer}"));
}

/// What the validator writes into `suite/`: complete pairs, or nothing.
fn validator_writes(w: &World, pairs: &[(&str, &str, &str)]) {
    let d = w.fake.join("suite");
    fs::create_dir_all(&d).unwrap();
    for (name, input, expected) in pairs {
        fs::write(d.join(format!("{name}.input")), input).unwrap();
        fs::write(d.join(format!("{name}.expected")), expected).unwrap();
    }
}

fn puzzle_issue_open(w: &mut World) {
    let body = PuzzleIssue {
        day: 5,
        part: 1,
        input: "2026/day-05/input.txt".into(),
        url: "https://adventofcode.com/2026/day/5".into(),
        text: PUZZLE_TEXT.into(),
    }
    .render();
    w.add_issue(DATA, 12, HASAMI, "OPEN", "puzzle day-05 part-1", "Day 5, part 1", &body);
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

fn validator_runs(w: &World) -> usize {
    rig_starts(w).iter().filter(|k| *k == "key-validator").count()
}

fn commented_rigs(w: &World) -> Vec<String> {
    let mut v: Vec<String> = w.new_results().iter().map(|r| r.rig.clone()).collect();
    v.sort();
    v
}

fn rows_of(text: &str) -> Vec<serde_json::Value> {
    text.lines().filter(|l| !l.trim().is_empty()).map(|l| serde_json::from_str(l).expect("a row is JSON")).collect()
}

/// The rows on `$AF_HOME/records/puzzle.jsonl`.
fn puzzle_rows(w: &World) -> Vec<serde_json::Value> {
    rows_of(&fs::read_to_string(w.af.join("records/puzzle.jsonl")).unwrap_or_default())
}

/// The rows committed on each pushed solver branch.
fn committed_rows(w: &World) -> Vec<serde_json::Value> {
    let bare = w.data_bare();
    let refs = git(&bare, &["for-each-ref", "--format=%(objectname)", "refs/heads/solve"]);
    let mut out = Vec::new();
    for commit in refs.lines() {
        let tree = git(&bare, &["ls-tree", "-r", "--name-only", commit]);
        for path in tree.lines().filter(|p| p.contains("records/") && p.ends_with(".jsonl")) {
            out.extend(rows_of(&git(&bare, &["show", &format!("{commit}:{path}")])));
        }
    }
    out
}

fn committed_row_of(w: &World, rig: &str) -> serde_json::Value {
    committed_rows(w)
        .into_iter()
        .find(|r| r["rig"] == rig && r["role"] == "solver")
        .unwrap_or_else(|| panic!("no committed row for {rig}"))
}

fn stuck_comments(w: &World) -> Vec<String> {
    w.comments()
        .into_iter()
        .filter(|(a, b)| a == SCOTT_ACCOUNT && b.starts_with(controller::STUCK_HEADLINE))
        .map(|(_, b)| b)
        .collect()
}


// ---- streams and plans ----------------------------------------------------------------------

const PLAN_OK: &str = "---\nprinciple: doubling\ncategory: number theory\ncues:\n  - \"Double the number\"\n---\n\n# Plan\n\n## Reasoning\n\nThe text says double.\n\n## Self-test\n\nAll tests ran; the run took 1 s.\n";
const PLAN_NO_SELF_TEST: &str = "---\nprinciple: doubling\ncategory: number theory\ncues:\n  - \"Double the number\"\n---\n\n# Plan\n\n## Reasoning\n\nThe text says double.\n";
const PLAN_ODD_CATEGORY: &str = "---\nprinciple: vibes\ncategory: astrology\ncues:\n  - \"Double\"\n---\n\n## Reasoning\n\nx\n\n## Self-test\n\nok\n";
const PLAN_NO_FRONT_MATTER: &str = "# Plan\n\n## Reasoning\n\nx\n\n## Self-test\n\nok\n";

fn claude_write(i: usize, path: &str) -> String {
    format!(
        "{{\"type\":\"assistant\",\"message\":{{\"id\":\"w{i}\",\"content\":[{{\"type\":\"tool_use\",\"id\":\"tw{i}\",\"name\":\"Write\",\"input\":{{\"file_path\":{},\"content\":\"x\"}}}}],\"usage\":{{\"input_tokens\":5,\"output_tokens\":5}}}}}}\n{{\"type\":\"user\",\"message\":{{\"content\":[{{\"type\":\"tool_result\",\"tool_use_id\":\"tw{i}\",\"content\":\"ok\",\"is_error\":false}}]}}}}\n",
        jstr(path)
    )
}

fn pi_write(i: usize, path: &str) -> String {
    format!(
        "{{\"type\":\"turn_start\"}}\n{{\"type\":\"tool_execution_start\",\"toolCallId\":\"c{i}\",\"toolName\":\"write\",\"args\":{{\"path\":{},\"content\":\"x\"}}}}\n{{\"type\":\"tool_execution_end\",\"toolCallId\":\"c{i}\",\"toolName\":\"write\",\"isError\":false,\"result\":{{\"content\":[{{\"type\":\"text\",\"text\":\"ok\"}}]}}}}\n{{\"type\":\"turn_end\"}}\n",
        jstr(path)
    )
}

fn set_stream(w: &World, rig: &str, text: &str) {
    fs::write(w.fake.join(format!("stream.key-{rig}")), text).unwrap();
}

fn set_plan(w: &World, rig: &str, text: &str) {
    fs::write(w.fake.join(format!("plan.key-{rig}")), text).unwrap();
}

/// A pass in which `rig` prints `stream` and leaves `plan` (when given) in its workspace; returns
/// the rig's solver rows from `puzzle.jsonl` and from the pushed branch, and the world.
fn rows_of_rig(name: &str, rig: &str, stream: Option<&str>, plan: Option<&str>) -> (World, Vec<serde_json::Value>) {
    let mut w = World::new(name);
    puzzle_issue_open(&mut w);
    if let Some(s) = stream {
        set_stream(&w, rig, s);
    }
    if let Some(p) = plan {
        set_plan(&w, rig, p);
    }
    w.run_ok(&[]);
    let mut rows: Vec<serde_json::Value> =
        puzzle_rows(&w).into_iter().filter(|r| r["rig"] == rig && r["role"] == "solver").collect();
    assert!(!rows.is_empty(), "{rig} wrote a row");
    rows.push(committed_row_of(&w, rig));
    (w, rows)
}

fn assert_field(rows: &[serde_json::Value], key: &str, want: serde_json::Value) {
    for r in rows {
        assert_eq!(r[key], want, "{key} in {r}");
    }
}

// ---- plan-first -----------------------------------------------------------------------------

#[test]
fn a_claude_code_stream_that_writes_plan_md_before_any_rs_file_is_plan_first() {
    let s = claude_write(1, "/work/PLAN.md") + &claude_write(2, "/work/day05/src/main.rs");
    let (_, rows) = rows_of_rig("cc-plan-first", "rig-a", Some(&s), None);
    assert_field(&rows, "plan_first", true.into());
}

#[test]
fn a_claude_code_stream_that_writes_an_rs_file_first_is_not_plan_first() {
    let s = claude_write(1, "/work/day05/src/lib.rs") + &claude_write(2, "/work/PLAN.md");
    let (_, rows) = rows_of_rig("cc-code-first", "rig-a", Some(&s), None);
    assert_field(&rows, "plan_first", false.into());
}

#[test]
fn a_claude_code_stream_that_never_writes_plan_md_is_not_plan_first() {
    let s = claude_write(1, "/work/day05/src/main.rs");
    let (_, rows) = rows_of_rig("cc-no-plan", "rig-a", Some(&s), None);
    assert_field(&rows, "plan_first", false.into());
}

#[test]
fn a_run_that_writes_nothing_is_not_plan_first() {
    let (_, rows) = rows_of_rig("cc-nothing", "rig-a", None, None);
    assert_field(&rows, "plan_first", false.into());
}

#[test]
fn a_pi_stream_that_writes_plan_md_before_any_rs_file_is_plan_first() {
    let s = pi_write(1, "PLAN.md") + &pi_write(2, "day05/src/main.rs");
    let (_, rows) = rows_of_rig("pi-plan-first", "rig-b", Some(&s), None);
    assert_field(&rows, "plan_first", true.into());
}

#[test]
fn a_pi_stream_that_writes_an_rs_file_first_is_not_plan_first() {
    let s = pi_write(1, "day05/src/main.rs") + &pi_write(2, "PLAN.md");
    let (_, rows) = rows_of_rig("pi-code-first", "rig-b", Some(&s), None);
    assert_field(&rows, "plan_first", false.into());
}

// ---- the crate's PLAN.md --------------------------------------------------------------------

#[test]
fn a_crate_with_a_plan_and_a_self_test_section_is_recorded_as_such() {
    let (_, rows) = rows_of_rig("plan-self-test", "rig-a", None, Some(PLAN_OK));
    assert_field(&rows, "plan_present", true.into());
    assert_field(&rows, "plan_self_test", true.into());
}

#[test]
fn a_crate_whose_plan_has_no_self_test_section_is_recorded_as_such() {
    let (_, rows) = rows_of_rig("plan-no-self-test", "rig-a", None, Some(PLAN_NO_SELF_TEST));
    assert_field(&rows, "plan_present", true.into());
    assert_field(&rows, "plan_self_test", false.into());
}

#[test]
fn a_crate_without_plan_md_is_recorded_as_such() {
    let (_, rows) = rows_of_rig("no-plan-file", "rig-a", None, None);
    assert_field(&rows, "plan_present", false.into());
    assert_field(&rows, "plan_self_test", false.into());
}

#[test]
fn the_front_matter_is_copied_into_the_record_row() {
    let (_, rows) = rows_of_rig("front-matter", "rig-a", None, Some(PLAN_OK));
    assert_field(&rows, "plan_front_matter", "present".into());
    assert_field(&rows, "principle", "doubling".into());
    assert_field(&rows, "category", "number theory".into());
}

#[test]
fn a_category_outside_the_list_is_recorded_as_other_beside_the_rigs_word() {
    let (_, rows) = rows_of_rig("odd-category", "rig-a", None, Some(PLAN_ODD_CATEGORY));
    assert_field(&rows, "category", "other".into());
    assert_field(&rows, "category_own", "astrology".into());
    assert_field(&rows, "principle", "vibes".into());
}

#[test]
fn every_category_in_the_list_is_kept_as_written() {
    let (_, rows) = rows_of_rig("sorting-category", "rig-a", None, Some(&PLAN_OK.replace("number theory", "sorting and selection")));
    assert_field(&rows, "category", "sorting and selection".into());
}

#[test]
fn a_plan_without_front_matter_is_recorded_as_missing() {
    let (_, rows) = rows_of_rig("no-front-matter", "rig-a", None, Some(PLAN_NO_FRONT_MATTER));
    assert_field(&rows, "plan_present", true.into());
    assert_field(&rows, "plan_front_matter", "missing".into());
    assert_field(&rows, "principle", serde_json::Value::Null);
    assert_field(&rows, "category", serde_json::Value::Null);
}

#[test]
fn the_row_of_each_rig_keeps_its_own_principle_and_category() {
    let mut w = World::new("two-rigs");
    puzzle_issue_open(&mut w);
    set_plan(&w, "rig-a", PLAN_OK);
    set_plan(&w, "rig-b", &PLAN_OK.replace("doubling", "shifting").replace("number theory", "bit manipulation"));
    w.run_ok(&[]);
    let (a, b) = (committed_row_of(&w, "rig-a"), committed_row_of(&w, "rig-b"));
    assert_eq!((a["principle"].as_str(), a["category"].as_str()), (Some("doubling"), Some("number theory")));
    assert_eq!((b["principle"].as_str(), b["category"].as_str()), (Some("shifting"), Some("bit manipulation")));
}

#[test]
fn plan_md_is_pushed_with_the_crate() {
    let (w, _) = rows_of_rig("plan-pushed", "rig-a", None, Some(PLAN_OK));
    let bare = w.data_bare();
    let refs = git(&bare, &["for-each-ref", "--format=%(objectname)", "refs/heads/solve"]);
    let mut found = false;
    for commit in refs.lines() {
        let tree = git(&bare, &["ls-tree", "-r", "--name-only", commit]);
        if tree.lines().any(|p| p == "2026/rigs/rig-a/day-05/PLAN.md") {
            let text = git(&bare, &["show", &format!("{commit}:2026/rigs/rig-a/day-05/PLAN.md")]);
            assert_eq!(text.trim_end(), PLAN_OK.trim_end());
            found = true;
        }
    }
    assert!(found, "2026/rigs/rig-a/day-05/PLAN.md is on rig-a's pushed branch");
}

// ---- the contract ---------------------------------------------------------------------------

fn contract(w: &World, key: &str, file: &str) -> String {
    fs::read_to_string(w.fake.join(format!("contracts/{key}.{file}")))
        .unwrap_or_else(|e| panic!("{key} had no {file} in its workspace: {e}"))
}

fn solver_contracts() -> Vec<String> {
    let mut w = World::new("solver-contract");
    puzzle_issue_open(&mut w);
    w.run_ok(&[]);
    rig_names()
        .into_iter()
        .map(|rig| {
            let key = format!("key-{rig}");
            let claude = contract(&w, &key, "CLAUDE.md");
            assert_eq!(claude, contract(&w, &key, "AGENTS.md"), "the same text in both files");
            claude
        })
        .collect()
}

#[test]
fn the_contract_asks_for_plan_md_before_any_code_then_red_green_then_a_self_test_in_that_order() {
    for claude in solver_contracts() {
        let t = claude.to_lowercase();
        for needle in ["plan.md", "before any code", "see it fail", "self-test", "cargo run --release"] {
            assert!(t.contains(needle), "{needle:?} missing from {claude}");
        }
        let plan = t.find("plan.md").unwrap();
        let red = t.find("see it fail").unwrap();
        let run = t.rfind("cargo run --release").unwrap();
        let self_test = t.rfind("self-test").unwrap();
        assert!(plan < red, "PLAN.md comes before the red-green construction: {claude}");
        assert!(red < self_test, "the self-test comes after construction: {claude}");
        assert!(red < run, "{claude}");
        assert!(t.find("before any code").unwrap() < red, "{claude}");
    }
}

