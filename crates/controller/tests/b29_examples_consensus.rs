//! Acceptance tests for B-29 (docs/plan.md#controller, #validator, #task-contract, #record):
//! the suite holds only the puzzle's examples; two or more rigs that print the same answer on
//! the input go to the gate by consensus, with no suite and no validator run; the solvers'
//! contract asks for red-green tests; and the record marks red-first runs and whether a result
//! went by the suite or by consensus. Standard library, `factory-core`, `serde_json` and
//! `controller`'s own constant, with the fakes of B-17's puzzle pass: the real `controller`
//! binary runs passes against a fake `gh` and `docker` on its PATH and real `git` over local
//! bare repositories.
//!
//! The spec names no field names for the record, so these tests fix them. Every solver row the
//! controller writes (`$AF_HOME/records/puzzle.jsonl`, and the row committed under
//! `2026/records/*.jsonl` on a pushed solver branch) has `"red_first": true|false`. Every row
//! committed with a result has `"gate_path": "suite"` or `"gate_path": "consensus"`, and
//! `"failed_examples"`, an array of the names (`"01"`, `"02"`, ...) of the suite cases the
//! binary failed, empty when it passed them all.
//!
//! The puzzle: "double the number". Examples 3 -> 6 and 10 -> 20, real input 21 -> 42. Each
//! test sets what the validator writes and what each rig's binary prints.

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
        let root = std::env::temp_dir().join(format!("b29-{}-{}-{name}", std::process::id(), N.fetch_add(1, Ordering::SeqCst)));
        let _ = fs::remove_dir_all(&root);
        let (fake, home, af, remotes) =
            (root.join("fake"), root.join("home"), root.join("af"), root.join("remotes"));
        for d in [&fake, &home, &af, &remotes, &fake.join("bin"), &fake.join("gh"), &home.join(".config/agent-factory"), &af.join("config")] {
            fs::create_dir_all(d).unwrap();
        }
        script(&fake.join("bin/gh"), FAKE_GH, &fake, &remotes);
        script(&fake.join("bin/docker"), FAKE_DOCKER, &fake, &remotes);
        // These tests script rig-a to rig-c. Any other rig in config/rigs.toml crashes, so a rig
        // added to the factory never changes which rigs agree.
        for name in rig_names().iter().filter(|n| !["rig-a", "rig-b", "rig-c"].contains(&n.as_str())) {
            fs::write(fake.join(format!("sol.key-{name}")), "exit 1\n").unwrap();
        }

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

// ---- consensus ------------------------------------------------------------------------------

#[test]
fn two_rigs_that_print_the_same_answer_go_to_the_gate_by_consensus_though_they_fail_an_example() {
    let mut w = World::new("consensus");
    puzzle_issue_open(&mut w);
    behave(&w, "rig-a", WRONG_ON_EXAMPLES_42);
    behave(&w, "rig-b", WRONG_ON_EXAMPLES_42);
    constant(&w, "rig-c", "9");
    w.run_ok(&[]);

    assert_eq!(commented_rigs(&w), ["rig-a", "rig-b"], "the agreeing rigs, and not rig-c");
    let results = w.new_results();
    assert!(results.iter().all(|r| r.answer.as_deref() == Some("42") && r.kind == "puzzle" && r.part == Some(1)));
    for r in &results {
        let body = w.comments().into_iter().find(|(_, b)| b.trim_end() == r.render()).expect("rendered exactly");
        assert_eq!(body.0, SCOTT_ACCOUNT);
        let tip = git(&w.data_bare(), &["rev-parse", &format!("refs/heads/{}", r.branch)]);
        assert_eq!(tip, r.commit, "each agreeing rig's branch is pushed");
    }
    assert_eq!(validator_runs(&w), 1, "consensus starts no validator run");
}

#[test]
fn each_consensus_result_is_recorded_as_consensus_with_the_examples_it_failed() {
    let mut w = World::new("consensus-rows");
    puzzle_issue_open(&mut w);
    behave(&w, "rig-a", WRONG_ON_EXAMPLES_42);
    behave(&w, "rig-b", WRONG_ON_EXAMPLES_42);
    constant(&w, "rig-c", "9");
    w.run_ok(&[]);

    for rig in ["rig-a", "rig-b"] {
        let row = committed_row_of(&w, rig);
        assert_eq!(row["gate_path"], "consensus", "{row}");
        let mut failed: Vec<String> =
            row["failed_examples"].as_array().expect("failed_examples is an array").iter().map(|v| v.as_str().unwrap().to_string()).collect();
        failed.sort();
        assert_eq!(failed, ["01", "02"], "{row}");
    }
}

#[test]
fn a_restart_does_not_comment_a_consensus_result_twice() {
    let mut w = World::new("consensus-restart");
    puzzle_issue_open(&mut w);
    behave(&w, "rig-a", WRONG_ON_EXAMPLES_42);
    behave(&w, "rig-b", WRONG_ON_EXAMPLES_42);
    constant(&w, "rig-c", "9");
    w.run_ok(&[]);
    assert_eq!(commented_rigs(&w), ["rig-a", "rig-b"]);
    next_second();
    w.run_ok(&[]);
    assert_eq!(commented_rigs(&w), ["rig-a", "rig-b"], "each is commented once");
}

#[test]
fn consensus_needs_no_suite_at_all() {
    let mut w = World::new("consensus-empty-suite");
    puzzle_issue_open(&mut w);
    validator_writes(&w, &[]);
    // B-70: on an empty suite the agreeing lines must name two models. rig-a and rig-b share one,
    // so rig-c, on another, prints the answer too.
    behave(&w, "rig-a", DOUBLE);
    behave(&w, "rig-b", DOUBLE);
    behave(&w, "rig-c", DOUBLE);
    w.run_ok(&[]);

    assert_eq!(commented_rigs(&w), ["rig-a", "rig-b", "rig-c"]);
    for rig in ["rig-a", "rig-b", "rig-c"] {
        let row = committed_row_of(&w, rig);
        assert_eq!(row["gate_path"], "consensus", "{row}");
        assert_eq!(row["failed_examples"].as_array().map(Vec::len), Some(0), "{row}");
    }
}

#[test]
fn a_consensus_answer_outside_the_bounds_is_not_commented() {
    let mut w = World::new("consensus-bounds");
    puzzle_issue_open(&mut w);
    seed_rejection(&mut w, "rig-c", "42", "too-high");
    behave(&w, "rig-a", WRONG_ON_EXAMPLES_42);
    behave(&w, "rig-b", WRONG_ON_EXAMPLES_42);
    constant(&w, "rig-c", "9");
    w.run_ok(&[]);
    assert!(commented_rigs(&w).is_empty(), "42 was called too high: {:?}", w.new_results());
    assert_solver_rows_say_red_first_or_not(&w);
}

#[test]
fn a_consensus_answer_inside_the_bounds_is_commented() {
    let mut w = World::new("consensus-in-bounds");
    puzzle_issue_open(&mut w);
    seed_rejection(&mut w, "rig-c", "50", "too-high");
    behave(&w, "rig-a", WRONG_ON_EXAMPLES_42);
    behave(&w, "rig-b", WRONG_ON_EXAMPLES_42);
    constant(&w, "rig-c", "9");
    w.run_ok(&[]);
    assert_eq!(commented_rigs(&w), ["rig-a", "rig-b"]);
}

#[test]
fn a_lone_answer_that_fails_an_example_is_not_commented() {
    let mut w = World::new("lone-failing");
    puzzle_issue_open(&mut w);
    behave(&w, "rig-a", WRONG_ON_EXAMPLES_42);
    constant(&w, "rig-b", "9");
    constant(&w, "rig-c", "8");
    w.run_ok(&[]);
    assert!(commented_rigs(&w).is_empty(), "{:?}", w.new_results());
    assert_eq!(validator_runs(&w), 1, "differing answers do not start the validator again");
    assert_solver_rows_say_red_first_or_not(&w);
}

#[test]
fn a_suite_passing_answer_two_lines_print_is_recorded_as_consensus_with_no_failed_example() {
    let mut w = World::new("suite-path");
    puzzle_issue_open(&mut w);
    behave(&w, "rig-a", DOUBLE);
    behave(&w, "rig-b", DOUBLE);
    behave(&w, "rig-c", CRASH_ON_REAL);
    w.run_ok(&[]);
    assert_eq!(commented_rigs(&w), ["rig-a", "rig-b"]);
    for rig in ["rig-a", "rig-b"] {
        let row = committed_row_of(&w, rig);
        assert_eq!(row["gate_path"], "consensus", "{row}");
        assert_eq!(row["failed_examples"].as_array().map(Vec::len), Some(0), "{row}");
    }
}

#[test]
fn a_lone_suite_passing_answer_is_not_commented_and_its_row_says_it_waits_for_a_second_line() {
    let mut w = World::new("suite-alone");
    puzzle_issue_open(&mut w);
    behave(&w, "rig-a", DOUBLE);
    constant(&w, "rig-b", "7");
    behave(&w, "rig-c", CRASH_ON_REAL);
    w.run_ok(&[]);
    assert!(commented_rigs(&w).is_empty(), "{:?}", w.new_results());
    let row = committed_row_of(&w, "rig-a");
    assert_eq!(row["failed_examples"].as_array().map(Vec::len), Some(0), "{row}");
    assert!(row["verdict"].as_str().unwrap_or("").contains("passed the suite; waits for a second line"), "{row}");
}

#[test]
fn an_empty_suite_with_differing_answers_is_commented_stuck_once() {
    let mut w = World::new("empty-differ");
    puzzle_issue_open(&mut w);
    validator_writes(&w, &[]);
    constant(&w, "rig-a", "41");
    constant(&w, "rig-b", "43");
    constant(&w, "rig-c", "44");
    for _ in 0..8 {
        next_second();
        w.run_ok(&[]);
        if !stuck_comments(&w).is_empty() {
            break;
        }
    }
    assert_eq!(stuck_comments(&w).len(), 1, "stuck is said once the seats have no run left");
    next_second();
    w.run_ok(&[]);
    next_second();
    w.run_ok(&[]);
    assert_eq!(stuck_comments(&w).len(), 1, "and never again");
    assert!(commented_rigs(&w).is_empty(), "no answer reached the gate");
}

// ---- the contracts --------------------------------------------------------------------------

fn contract(w: &World, key: &str, file: &str) -> String {
    fs::read_to_string(w.fake.join(format!("contracts/{key}.{file}")))
        .unwrap_or_else(|e| panic!("{key} had no {file} in its workspace: {e}"))
}

#[test]
fn the_solvers_contract_asks_for_red_green_tests() {
    let mut w = World::new("solver-contract");
    puzzle_issue_open(&mut w);
    w.run_ok(&[]);
    for rig in rig_names() {
        let key = format!("key-{rig}");
        let claude = contract(&w, &key, "CLAUDE.md");
        assert_eq!(claude, contract(&w, &key, "AGENTS.md"), "the same text in both files");
        let text = claude.to_lowercase();
        for needle in ["red", "green", "see it fail", "cargo test", "different parameter", "function that takes the parameter"] {
            assert!(text.contains(needle), "{needle:?} missing from {claude}");
        }
        assert!(text.contains("puzzle.md") && text.contains("cargo run --release"), "{claude}");
    }
}

#[test]
fn the_validators_contract_asks_for_the_examples_and_nothing_it_infers() {
    let mut w = World::new("validator-contract");
    puzzle_issue_open(&mut w);
    w.run_ok(&[]);
    let claude = contract(&w, "key-validator", "CLAUDE.md");
    assert_eq!(claude, contract(&w, "key-validator", "AGENTS.md"));
    let text = claude.to_lowercase();
    for needle in ["example", "states the answer", "different parameter", "intermediate", "suite/", ".expected"] {
        assert!(text.contains(needle), "{needle:?} missing from {claude}");
    }
    assert!(!text.contains("cases you can infer"), "the validator infers no case: {claude}");
    assert!(!text.contains("infer from"), "{claude}");
}

#[test]
fn the_validators_prompt_asks_for_the_examples_only() {
    let mut w = World::new("validator-prompt");
    puzzle_issue_open(&mut w);
    w.run_ok(&[]);
    let mut seen = 0;
    for e in fs::read_dir(w.fake.join("prompts")).unwrap().flatten() {
        if !e.file_name().to_string_lossy().starts_with("key-validator.") {
            continue;
        }
        seen += 1;
        let prompt = fs::read_to_string(e.path()).unwrap().to_lowercase();
        assert!(prompt.contains("example"), "{prompt}");
        assert!(!prompt.contains("you can infer"), "{prompt}");
    }
    assert!(seen >= 1);
}

// ---- red-first ------------------------------------------------------------------------------

const RED: &str = "running 3 tests\ntest tests::example_one ... FAILED\n\ntest result: FAILED. 2 passed; 1 failed; 0 ignored";
const COMPILE_ERROR: &str = "error[E0425]: cannot find function `solve` in this scope\nerror: could not compile `day05` (lib test) due to 1 previous error";
const GREEN: &str = "running 3 tests\ntest tests::example_one ... ok\n\ntest result: ok. 3 passed; 0 failed; 0 ignored";

/// Writes the stream rig-a prints: one Bash call and its result per entry, as
/// (command, output, is_error).
fn stream_of(w: &World, rig: &str, calls: &[(&str, &str, bool)]) {
    let mut text = String::new();
    for (i, (command, output, is_error)) in calls.iter().enumerate() {
        text.push_str(&format!(
            "{{\"type\":\"assistant\",\"message\":{{\"id\":\"m{i}\",\"content\":[{{\"type\":\"tool_use\",\"id\":\"t{i}\",\"name\":\"Bash\",\"input\":{{\"command\":{}}}}}],\"usage\":{{\"input_tokens\":5,\"output_tokens\":5}}}}}}\n",
            jstr(command)
        ));
        text.push_str(&format!(
            "{{\"type\":\"user\",\"message\":{{\"content\":[{{\"type\":\"tool_result\",\"tool_use_id\":\"t{i}\",\"content\":{},\"is_error\":{is_error}}}]}}}}\n",
            jstr(output)
        ));
    }
    fs::write(w.fake.join(format!("stream.key-{rig}")), text).unwrap();
}

/// Runs a pass where rig-a's stream is `calls`, and returns rig-a's solver rows from both places.
fn red_first_of(name: &str, calls: &[(&str, &str, bool)]) -> Vec<serde_json::Value> {
    let mut w = World::new(name);
    puzzle_issue_open(&mut w);
    stream_of(&w, "rig-a", calls);
    w.run_ok(&[]);
    let mut rows: Vec<serde_json::Value> =
        puzzle_rows(&w).into_iter().filter(|r| r["rig"] == "rig-a" && r["role"] == "solver").collect();
    assert!(!rows.is_empty(), "rig-a wrote a row");
    rows.push(committed_row_of(&w, "rig-a"));
    rows
}

fn assert_red_first(rows: &[serde_json::Value], want: bool) {
    for r in rows {
        assert_eq!(r["red_first"], serde_json::Value::Bool(want), "{r}");
    }
}

#[test]
fn a_failing_cargo_test_before_a_passing_one_is_red_first() {
    let rows = red_first_of("red-green", &[("cargo test", RED, true), ("cargo test", GREEN, false)]);
    assert_red_first(&rows, true);
}

#[test]
fn a_compile_error_before_the_first_pass_is_red_first() {
    let rows = red_first_of("compile-green", &[("cd day05 && cargo test --offline", COMPILE_ERROR, true), ("cargo test", GREEN, false)]);
    assert_red_first(&rows, true);
}

#[test]
fn a_run_whose_first_cargo_test_passes_is_not_red_first() {
    let rows = red_first_of("green-first", &[("cargo test", GREEN, false), ("cargo test", RED, true), ("cargo test", GREEN, false)]);
    assert_red_first(&rows, false);
}

#[test]
fn a_failure_that_is_not_a_cargo_test_does_not_make_a_run_red_first() {
    let rows = red_first_of(
        "noise-then-green",
        &[("ls /nonexistent", "ls: cannot access '/nonexistent'", true), ("cargo build --release", COMPILE_ERROR, true), ("cargo test", GREEN, false)],
    );
    assert_red_first(&rows, false);
}

#[test]
fn a_run_that_never_ran_cargo_test_is_not_red_first() {
    let rows = red_first_of("no-test", &[("ls", "Cargo.toml", false)]);
    assert_red_first(&rows, false);
}

/// A round's work directory is named by the second it starts in, so passes are a second apart.
fn next_second() {
    std::thread::sleep(Duration::from_millis(1100));
}

fn assert_solver_rows_say_red_first_or_not(w: &World) {
    let rows: Vec<_> = puzzle_rows(w).into_iter().filter(|r| r["role"] == "solver").collect();
    assert!(!rows.is_empty(), "the solvers wrote rows");
    for r in rows {
        assert!(r["red_first"].is_boolean(), "a solver row says whether the run was red-first: {r}");
    }
}
