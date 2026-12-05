//! Acceptance tests for B-38 (docs/plan.md#task-contract, #explainer): `PLAN.md` becomes each
//! rig's running decision log. The task contract asks for a `Decisions` section with numbered
//! entries `D1`, `D2` and on, appended as choices are made; the controller runs a coverage check
//! on every run's `PLAN.md` and records which parts are present; the explainer's prompt takes the
//! why from `PLAN.md`, and the pointer check accepts `PLAN.md:line` and `D`-numbers that exist and
//! fails ones that do not. Standard library, `factory-core`, `serde_json` and `controller`, with
//! the fakes of B-32 (the real `controller` binary against a fake `gh` and `docker` and real
//! `git` over local bare repositories).
//!
//! The spec names no field names, so these tests fix them. Every solver row (`puzzle.jsonl` and
//! the row committed on the pushed solver branch) has:
//! - `"plan_coverage_ok": true|false`: the plan holds the front matter with `principle`,
//!   `category` and `cues`, a `Reasoning` section, at least one numbered entry in `Decisions`,
//!   and a `Self-test` section (false without a `PLAN.md`);
//! - `"plan_missing"`: an array naming each missing part, from `front_matter`, `principle`,
//!   `category`, `cues`, `reasoning`, `decisions` and `self_test`; empty for a complete plan.
//!   Without front matter, `front_matter` is among them.
//!
//! A decision entry is a line that begins with `D<n>` after optional `#`, `*`, `-` and spaces,
//! under a heading `Decisions`, such as `### D1: chose a heap`. For the explainer, `controller::
//! explainer::check_pointers` treats a backticked `D<n>` in a decision record as a pointer to the
//! entry of that rig's `PLAN.md` (in its crate), and `PLAN.md:<line>` as a line of that file.
//! The prompt names `PLAN.md:` line pointers and `D3`-style numbers.

#![allow(dead_code)]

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
        let root = std::env::temp_dir().join(format!("b38-{}-{}-{name}", std::process::id(), N.fetch_add(1, Ordering::SeqCst)));
        let _ = fs::remove_dir_all(&root);
        let (fake, home, af, remotes) =
            (root.join("fake"), root.join("home"), root.join("af"), root.join("remotes"));
        for d in [&fake, &home, &af, &remotes, &fake.join("bin"), &fake.join("gh"), &home.join(".config/agent-factory"), &af.join("config")] {
            fs::create_dir_all(d).unwrap();
        }
        script(&fake.join("bin/gh"), FAKE_GH, &fake, &remotes);
        script(&fake.join("bin/docker"), FAKE_DOCKER, &fake, &remotes);

        // The two repositories GitHub would hold.
        let rigs_toml = fs::read_to_string(repo_root().join("config/rigs.toml")).unwrap();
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

fn rig_names() -> Vec<String> {
    let text = fs::read_to_string(repo_root().join("config/rigs.toml")).unwrap();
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



// ---- helpers for plans ----------------------------------------------------------------------

const FM: &str = "---\nprinciple: doubling\ncategory: number theory\ncues:\n  - \"Double the number\"\n---\n\n";
const REASONING: &str = "## Reasoning\n\nThe text says double.\n\n";
const DECISIONS: &str = "## Decisions\n\n### D1: chose u64\n\nWhy: the input is small. Set aside: i32.\n\n### D2: changed course to a loop\n\nWhy: the first try failed.\n\n";
const SELF_TEST: &str = "## Self-test\n\nAll tests ran.\n";

fn plan(fm: &str, reasoning: &str, decisions: &str, self_test: &str) -> String {
    format!("{fm}# Plan\n\n{reasoning}{decisions}{self_test}")
}

fn set_plan(w: &World, rig: &str, text: &str) {
    fs::write(w.fake.join(format!("plan.key-{rig}")), text).unwrap();
}

fn rows_for(name: &str, text: Option<&str>) -> Vec<serde_json::Value> {
    let mut w = World::new(name);
    puzzle_issue_open(&mut w);
    if let Some(t) = text {
        set_plan(&w, "rig-a", t);
    }
    w.run_ok(&[]);
    let mut rows: Vec<serde_json::Value> =
        puzzle_rows(&w).into_iter().filter(|r| r["rig"] == "rig-a" && r["role"] == "solver").collect();
    assert!(!rows.is_empty(), "rig-a wrote a row");
    rows.push(committed_row_of(&w, "rig-a"));
    rows
}

fn missing(row: &serde_json::Value) -> Vec<String> {
    let mut v: Vec<String> = row["plan_missing"]
        .as_array()
        .unwrap_or_else(|| panic!("plan_missing is an array in {row}"))
        .iter()
        .map(|x| x.as_str().unwrap().to_string())
        .collect();
    v.sort();
    v
}

fn check(name: &str, text: &str, want_ok: bool, want_missing: &[&str]) {
    for row in rows_for(name, Some(text)) {
        assert_eq!(row["plan_coverage_ok"], want_ok, "plan_coverage_ok in {row}");
        let mut want: Vec<String> = want_missing.iter().map(|s| s.to_string()).collect();
        want.sort();
        assert_eq!(missing(&row), want, "plan_missing in {row}");
    }
}

// ---- the contract ---------------------------------------------------------------------------

fn solver_contracts() -> Vec<String> {
    let mut w = World::new("solver-contract");
    puzzle_issue_open(&mut w);
    w.run_ok(&[]);
    rig_names()
        .into_iter()
        .map(|rig| {
            let key = format!("key-{rig}");
            let read = |f: &str| {
                fs::read_to_string(w.fake.join(format!("contracts/{key}.{f}")))
                    .unwrap_or_else(|e| panic!("{key} had no {f}: {e}"))
            };
            let claude = read("CLAUDE.md");
            assert_eq!(claude, read("AGENTS.md"), "the same text in both files");
            claude
        })
        .collect()
}

#[test]
fn the_contract_asks_for_a_decisions_log_with_numbered_entries_appended_as_choices_are_made() {
    for claude in solver_contracts() {
        let t = claude.to_lowercase();
        assert!(claude.contains("Decisions") && claude.contains("PLAN.md"), "{claude}");
        for needle in ["append", "d1", "d2", "set aside", "course", "why", "chose"] {
            assert!(t.contains(needle), "{needle:?} missing from {claude}");
        }
        let d = claude.find("Decisions").unwrap();
        let plan = claude.find("PLAN.md").unwrap();
        assert!(plan < d, "the log is asked for after PLAN.md is introduced");
    }
}

#[test]
fn the_contract_has_the_log_written_as_the_rig_works_and_part_two_continuing_it() {
    for claude in solver_contracts() {
        let t = claude.to_lowercase();
        let d = t.find("decisions").expect("Decisions named");
        let tail = &t[d..];
        assert!(
            ["at that moment", "as you go", "as you work", "when you make", "whenever"].iter().any(|n| t.contains(n)),
            "the entry is written when the choice is made: {claude}"
        );
        assert!(tail.contains("part 2") || t[..d].contains("part 2") && tail.contains("continue"), "{claude}");
        assert!(t.contains("continue"), "part 2 continues the same log: {claude}");
    }
}

#[test]
fn the_contract_keeps_its_earlier_phases() {
    for claude in solver_contracts() {
        let t = claude.to_lowercase();
        for needle in ["before any code", "see it fail", "self-test", "reasoning", "cues"] {
            assert!(t.contains(needle), "{needle:?} missing from {claude}");
        }
    }
}

// ---- the coverage check ---------------------------------------------------------------------

#[test]
fn a_complete_plan_passes_the_coverage_check() {
    check("cov-complete", &plan(FM, REASONING, DECISIONS, SELF_TEST), true, &[]);
}

#[test]
fn a_plan_without_a_self_test_section_names_it() {
    check("cov-no-self-test", &plan(FM, REASONING, DECISIONS, ""), false, &["self_test"]);
}

#[test]
fn a_plan_without_a_decisions_section_names_it() {
    check("cov-no-decisions", &plan(FM, REASONING, "", SELF_TEST), false, &["decisions"]);
}

#[test]
fn a_decisions_section_without_an_entry_is_missing() {
    let empty = "## Decisions\n\nNothing was decided yet.\n\n";
    check("cov-empty-decisions", &plan(FM, REASONING, empty, SELF_TEST), false, &["decisions"]);
}

#[test]
fn an_unnumbered_entry_is_not_an_entry() {
    let loose = "## Decisions\n\n### I chose a heap\n\nbecause.\n\n";
    check("cov-unnumbered", &plan(FM, REASONING, loose, SELF_TEST), false, &["decisions"]);
}

#[test]
fn one_entry_is_enough() {
    let one = "## Decisions\n\n### D1: chose a heap\n\nwhy.\n\n";
    check("cov-one-entry", &plan(FM, REASONING, one, SELF_TEST), true, &[]);
}

#[test]
fn a_d_number_outside_the_decisions_section_is_not_an_entry() {
    let text = plan(FM, &format!("{REASONING}### D1: chose a heap\n\n"), "", SELF_TEST);
    check("cov-d-elsewhere", &text, false, &["decisions"]);
}

#[test]
fn a_plan_without_a_reasoning_section_names_it() {
    check("cov-no-reasoning", &plan(FM, "", DECISIONS, SELF_TEST), false, &["reasoning"]);
}

#[test]
fn a_plan_without_cues_names_them() {
    let fm = "---\nprinciple: doubling\ncategory: number theory\n---\n\n";
    check("cov-no-cues", &plan(fm, REASONING, DECISIONS, SELF_TEST), false, &["cues"]);
}

#[test]
fn a_plan_without_a_principle_names_it() {
    let fm = "---\ncategory: number theory\ncues:\n  - \"Double\"\n---\n\n";
    check("cov-no-principle", &plan(fm, REASONING, DECISIONS, SELF_TEST), false, &["principle"]);
}

#[test]
fn a_plan_without_a_category_names_it() {
    let fm = "---\nprinciple: doubling\ncues:\n  - \"Double\"\n---\n\n";
    check("cov-no-category", &plan(fm, REASONING, DECISIONS, SELF_TEST), false, &["category"]);
}

#[test]
fn a_plan_without_front_matter_names_it() {
    for row in rows_for("cov-no-fm", Some(&plan("", REASONING, DECISIONS, SELF_TEST))) {
        assert_eq!(row["plan_coverage_ok"], false, "{row}");
        let m = missing(&row);
        assert!(m.contains(&"front_matter".to_string()), "{m:?}");
        assert!(!m.contains(&"reasoning".to_string()) && !m.contains(&"decisions".to_string()), "{m:?}");
    }
}

#[test]
fn a_plan_missing_several_parts_names_each() {
    let text = format!("{FM}# Plan\n");
    check("cov-several", &text, false, &["reasoning", "decisions", "self_test"]);
}

#[test]
fn a_crate_without_plan_md_fails_the_coverage_check() {
    for row in rows_for("cov-no-file", None) {
        assert_eq!(row["plan_coverage_ok"], false, "{row}");
        assert!(!missing(&row).is_empty(), "{row}");
    }
}

#[test]
fn the_existing_plan_fields_are_still_recorded() {
    for row in rows_for("cov-keeps-fields", Some(&plan(FM, REASONING, DECISIONS, SELF_TEST))) {
        assert_eq!(row["plan_present"], true);
        assert_eq!(row["plan_self_test"], true);
        assert_eq!(row["principle"], "doubling");
        assert_eq!(row["category"], "number theory");
    }
}

// ---- the explainer takes the why from PLAN.md -----------------------------------------------

use controller::explainer::{check_pointers, prompt};

static M: AtomicUsize = AtomicUsize::new(0);

const RIGS: [&str; 2] = ["alpha", "beta"];

fn tmp() -> PathBuf {
    let p = std::env::temp_dir().join(format!("b38-ex-{}-{}", std::process::id(), M.fetch_add(1, Ordering::SeqCst)));
    let _ = fs::remove_dir_all(&p);
    fs::create_dir_all(&p).unwrap();
    p
}

fn write(root: &Path, rel: &str, text: &str) {
    let p = root.join(rel);
    fs::create_dir_all(p.parent().unwrap()).unwrap();
    fs::write(p, text).unwrap();
}

fn crate_dir(rig: &str) -> String {
    format!("2026/rigs/{rig}/day-03")
}

fn decision(cites: &str) -> String {
    let mut s = String::from("---\nprinciple: heap\ncategory: sorting and selection\ncatalog_version: 1\n---\n\n# Decision record\n");
    for h in ["Cues", "Design decisions", "Alternatives", "Departures", "Tests and self-test", "Limits"] {
        s.push_str(&format!("\n## {h}\n\nThe rig said so ({cites}).\n"));
    }
    s
}

const PLAN_TEXT: &str = "---\nprinciple: heap\ncategory: sorting and selection\ncues:\n  - \"smallest\"\n---\n\n# Plan\n\n## Reasoning\n\nBecause.\n\n## Decisions\n\n### D1: chose a heap\n\nwhy\n\n### D2: dropped the sort\n\nwhy\n\n## Self-test\n\nok\n";

fn repo(cites_beta: &str) -> PathBuf {
    let root = tmp();
    for rig in RIGS {
        let d = crate_dir(rig);
        let cites = if rig == "beta" { cites_beta } else { "`D1`, `PLAN.md:3`" };
        write(&root, &format!("{d}/DECISION.md"), &decision(cites));
        write(&root, &format!("{d}/TRANSCRIPT.md"), "# Transcript\n\nT1 text\n");
        write(&root, &format!("{d}/PLAN.md"), PLAN_TEXT);
        write(&root, &format!("{d}/src/main.rs"), "fn main() {}\n");
    }
    write(&root, "2026/book/README.md", "# Book\n");
    write(&root, "2026/book/day-03.md", "# Day 3\n\n## Part 1\n\ntext\n");
    root
}

fn any(problems: &[String], needle: &str) -> bool {
    problems.iter().any(|p| p.contains(needle))
}

#[test]
fn the_prompt_names_plan_md_as_the_source_of_the_reasoning() {
    let p = prompt(3, 1, &RIGS);
    let lower = p.to_lowercase();
    for rig in RIGS {
        assert!(p.contains(&format!("{}/PLAN.md", crate_dir(rig))), "{rig}'s PLAN.md named: {p}");
    }
    assert!(lower.contains("why"), "the why comes from PLAN.md: {p}");
    assert!(p.contains("PLAN.md:"), "PLAN.md:line pointers are asked for: {p}");
    assert!(p.contains("D3") || lower.contains("decision number"), "decision numbers are asked for: {p}");
    assert!(lower.contains("decisions"), "the Decisions log is named: {p}");
}

#[test]
fn pointers_to_plan_md_lines_and_decision_numbers_that_exist_pass() {
    let root = repo("`D2`, `PLAN.md:1`, `PLAN.md:20`, `T1`");
    assert_eq!(check_pointers(&root, 2026, 3, &RIGS), Vec::<String>::new());
}

#[test]
fn a_plan_line_past_the_end_fails() {
    let root = repo("`PLAN.md:99`");
    let problems = check_pointers(&root, 2026, 3, &RIGS);
    assert!(any(&problems, "PLAN.md:99"), "{problems:?}");
    assert!(!any(&problems, "alpha"), "{problems:?}");
}

#[test]
fn a_decision_number_that_does_not_exist_fails() {
    let root = repo("`D7`");
    let problems = check_pointers(&root, 2026, 3, &RIGS);
    assert!(any(&problems, "D7"), "{problems:?}");
    assert!(!any(&problems, "alpha"), "the clean rig is not blamed: {problems:?}");
}

#[test]
fn a_decision_number_of_another_rigs_plan_does_not_count() {
    let root = repo("`D3`");
    write(&root, &format!("{}/PLAN.md", crate_dir("alpha")), &format!("{PLAN_TEXT}\n### D3: only alpha\n"));
    let problems = check_pointers(&root, 2026, 3, &RIGS);
    assert!(any(&problems, "D3"), "{problems:?}");
}

#[test]
fn a_decision_number_fails_when_the_rig_has_no_plan() {
    let root = repo("`D1`");
    fs::remove_file(root.join(format!("{}/PLAN.md", crate_dir("beta")))).unwrap();
    let problems = check_pointers(&root, 2026, 3, &RIGS);
    assert!(any(&problems, "D1") || any(&problems, "PLAN.md"), "{problems:?}");
    assert!(any(&problems, "beta"), "{problems:?}");
}

#[test]
fn a_d_number_in_the_decision_record_outside_a_code_span_is_not_a_pointer() {
    let root = repo("`D1`");
    let d = decision("`D1`") + "\nThe D9 idea was never used.\n";
    write(&root, &format!("{}/DECISION.md", crate_dir("beta")), &d);
    assert_eq!(check_pointers(&root, 2026, 3, &RIGS), Vec::<String>::new());
}
