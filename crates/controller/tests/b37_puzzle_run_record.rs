//! Acceptance tests for B-37 (docs/plan.md#record): the puzzle pass writes each seat's row as a
//! full, priced run record, with tokens by type, wall time and lines of code, for Claude Code,
//! pi and Codex. Standard library, `factory-core`, `serde_json` and `controller`'s own
//! constants, with the fakes of B-32: the real `controller` binary runs a pass against a fake
//! `gh` and `docker` on its PATH and real `git` over local bare repositories. The fake docker
//! prints a recorded stream per rig (`$F/stream.<key>`), can sleep (`$F/sleep.<key>`), and can
//! leave extra Rust files in the crate (`$F/src.<key>/`).
//!
//! The spec names no field names beyond `RunRecord`'s, so these tests fix them. Every seat's row
//! on `$AF_HOME/records/puzzle.jsonl` (the validator's too), and the row committed under
//! `2026/records/*.jsonl` for a solver, has every `RunRecord` field under its own name:
//! strings `rig harness harness_version model provider effort controller controller_version
//! language issue_kind issue_id role started_at ended_at mode`; numbers `wall_seconds
//! model_seconds tokens_input tokens_cached tokens_output tokens_reasoning cost_usd tool_calls
//! test_runs failed_builds failed_attempts build_seconds run_seconds lines_of_code`; and the keys
//! `queue_wait_seconds`, `answer` and `verdict` (null or of their type). `RunRecord` has no field
//! for cache writes, so the row adds the number `tokens_cache_write`. `tokens_cached` is the
//! cache reads. Beside them the row keeps the puzzle's own fields: `kind`, `gate_path`,
//! `failed_examples`, `red_first`, `plan_first`, `principle` and `category`.
//!
//! Prices come from `config/litellm.yaml`, which the world also copies to `$AF_HOME/config`.
//! `started_at` and `ended_at` are RFC 3339 in UTC ending in `Z`. For Codex, whose `input_tokens`
//! hold its cached input, `tokens_input` is either the reported input or the input without the
//! cached part; the cost prices the cached part once, at the cache-read price.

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
[ -f "$F/sleep.$key" ] && sleep "$(cat $F/sleep.$key)"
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
  [ -d "$F/src.$key" ] && cp -r "$F/src.$key/." "$ws/day05/src/"
  [ -d "$F/src.$key" ] && seq 1 10 > "$ws/day05/README.md"
  printf 'target/\n' > "$ws/.gitignore"
  [ -f "$F/plan.$key" ] && cp "$F/plan.$key" "$ws/PLAN.md"
  sol="$ws/solution.sh"
  { echo '#!/bin/sh'; echo '[ -n "$FAKE_IN_DOCKER" ] || echo host >> __F__/host-ran'; } > "$sol"
  if [ -f "$F/sol.$key" ]; then cat "$F/sol.$key" >> "$sol"
  else echo 'read n < input.txt; echo $((n * 2))' >> "$sol"; fi
  chmod +x "$sol"
fi
[ -f "$F/stream.$key" ] || printf '%s\n' '{"type":"result","subtype":"success"}'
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
        let root = std::env::temp_dir().join(format!("b37-{}-{}-{name}", std::process::id(), N.fetch_add(1, Ordering::SeqCst)));
        let _ = fs::remove_dir_all(&root);
        let (fake, home, af, remotes) =
            (root.join("fake"), root.join("home"), root.join("af"), root.join("remotes"));
        for d in [&fake, &home, &af, &remotes, &fake.join("bin"), &fake.join("gh"), &home.join(".config/agent-factory"), &af.join("config")] {
            fs::create_dir_all(d).unwrap();
        }
        script(&fake.join("bin/gh"), FAKE_GH, &fake, &remotes);
        script(&fake.join("bin/docker"), FAKE_DOCKER, &fake, &remotes);

        // The two repositories GitHub would hold.
        let rigs_toml = fs::read_to_string(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/rigs.toml")).unwrap();
        fs::write(af.join("config/rigs.toml"), &rigs_toml).unwrap();
        furnish(&af);
        fs::copy(repo_root().join("config/litellm.yaml"), af.join("config/litellm.yaml")).unwrap();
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

fn rig_names() -> Vec<String> {
    let text = fs::read_to_string(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/rigs.toml")).unwrap();
    RigConfig::parse(&text).unwrap().rigs.into_iter().map(|r| r.name).collect()
}


fn rig_starts(w: &World) -> Vec<String> {
    w.log("rigs.log")
        .lines()
        .filter_map(|l| l.strip_prefix("RIG "))
        .map(|l| l.split_whitespace().next().unwrap().to_string())
        .collect()
}



use std::sync::OnceLock;

use serde_json::{Value, json};

// ---- recorded streams -----------------------------------------------------------------------

const DOUBLE: &str = "read n < input.txt; echo $((n * 2))";
const WRONG_ON_EXAMPLES_42: &str = "read n < input.txt; if [ \"$n\" = 21 ]; then echo 42; else echo 7; fi";
const PLAN_OK: &str = "---\nprinciple: doubling\ncategory: number theory\ncues:\n  - \"Double the number\"\n---\n\n# Plan\n\n## Reasoning\n\nThe text says double.\n\n## Self-test\n\nAll tests ran.\n";

/// Claude Code, Opus: input 1200, cache reads 8000, cache writes 2000, output 500; its own cost
/// figure is 99 and its API time 4.2 s.
const CLAUDE_OPUS: &str = r#"{"type":"assistant","message":{"id":"m1","content":[{"type":"text","text":"ok"}],"usage":{"input_tokens":1000,"cache_creation_input_tokens":2000,"cache_read_input_tokens":3000,"output_tokens":400}}}
{"type":"assistant","message":{"id":"m1","content":[{"type":"tool_use","id":"t1","name":"Bash","input":{"command":"cargo test"}}],"usage":{"input_tokens":1000,"cache_creation_input_tokens":2000,"cache_read_input_tokens":3000,"output_tokens":400}}}
{"type":"user","message":{"content":[{"type":"tool_result","tool_use_id":"t1","content":"ok"}]}}
{"type":"assistant","message":{"id":"m2","content":[{"type":"text","text":"done"}],"usage":{"input_tokens":200,"cache_creation_input_tokens":0,"cache_read_input_tokens":5000,"output_tokens":100}}}
{"type":"result","subtype":"success","total_cost_usd":99.0,"duration_ms":9000,"duration_api_ms":4200}
"#;
// 1200*4e-6 + 500*2e-5 + 8000*2e-7 + 2000*5e-6
const CLAUDE_OPUS_COST: f64 = 0.0048 + 0.01 + 0.0016 + 0.01;

/// Claude Code on the coder model: tokens, but no price.
const CLAUDE_CODER: &str = r#"{"type":"assistant","message":{"id":"m1","content":[{"type":"tool_use","id":"t1","name":"Bash","input":{"command":"ls"}}],"usage":{"input_tokens":700,"cache_creation_input_tokens":50,"cache_read_input_tokens":900,"output_tokens":60}}}
{"type":"result","subtype":"success","total_cost_usd":5.0,"duration_api_ms":1500}
"#;

fn pi(input: u64, output: u64, cache_read: u64, cache_write: u64) -> String {
    let usage = json!({"input":input,"output":output,"cacheRead":cache_read,"cacheWrite":cache_write,"totalTokens":input+output+cache_read+cache_write,"cost":{"total":77.0}});
    let lines = [
        json!({"type":"agent_start"}),
        json!({"type":"turn_start"}),
        json!({"type":"message_end","message":{"role":"user","content":[{"type":"text","text":"go"}]}}),
        json!({"type":"message_end","message":{"role":"assistant","content":[],"usage":usage}}),
        json!({"type":"tool_execution_start","toolCallId":"c1","toolName":"bash","args":{"command":"cargo test"}}),
        json!({"type":"tool_execution_end","toolCallId":"c1","toolName":"bash","isError":false}),
        json!({"type":"turn_end","message":{"role":"assistant","usage":usage}}),
        json!({"type":"agent_end"}),
    ];
    lines.iter().map(|l| l.to_string() + "\n").collect()
}

fn codex(input: u64, cached: u64, output: u64, reasoning: u64) -> String {
    let lines = [
        json!({"type":"thread.started","thread_id":"t-1"}),
        json!({"type":"turn.started"}),
        json!({"type":"item.started","item":{"id":"i1","type":"command_execution","command":"cargo test","aggregated_output":"","exit_code":null,"status":"in_progress"}}),
        json!({"type":"item.completed","item":{"id":"i1","type":"command_execution","command":"cargo test","aggregated_output":"ok","exit_code":0,"status":"completed"}}),
        json!({"type":"turn.completed","usage":{"input_tokens":input,"cached_input_tokens":cached,"output_tokens":output,"reasoning_output_tokens":reasoning}}),
    ];
    lines.iter().map(|l| l.to_string() + "\n").collect()
}

const VALIDATOR_STREAM: &str = r#"{"type":"assistant","message":{"id":"v1","content":[{"type":"text","text":"suite"}],"usage":{"input_tokens":1000,"cache_creation_input_tokens":800,"cache_read_input_tokens":4000,"output_tokens":200}}}
{"type":"result","subtype":"success","total_cost_usd":50.0,"duration_api_ms":2500}
"#;
// fable (B-88): 1000*8e-6 + 200*4e-5 + 4000*2e-7 + 800*1e-5
const VALIDATOR_COST: f64 = 0.008 + 0.008 + 0.0008 + 0.008;

/// The fixture crate: 5 + 3 non-blank lines of Rust, with blank and whitespace-only lines
/// between, and a README that is not Rust.
fn write_crate_sources(dir: &Path) {
    fs::create_dir_all(dir).unwrap();
    fs::write(dir.join("main.rs"), "mod util;\n\nfn main() {\n    let n = 1;\n   \n\t\n    util::go(n);\n}\n\n").unwrap();
    fs::write(dir.join("util.rs"), "pub fn go(n: u32) {\n    let _ = n;\n}\n\n  \n").unwrap();
}
const CRATE_LINES: u64 = 5 + 3;

// ---- one shared pass ------------------------------------------------------------------------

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

fn behave(w: &World, rig: &str, body: &str) {
    fs::write(w.fake.join(format!("sol.key-{rig}")), format!("{body}\n")).unwrap();
}

fn world() -> &'static World {
    static W: OnceLock<World> = OnceLock::new();
    W.get_or_init(|| {
        let mut w = World::new("shared");
        puzzle_issue_open(&mut w);
        let put = |rig: &str, text: &str| fs::write(w.fake.join(format!("stream.key-{rig}")), text).unwrap();
        // rig-a: Claude Code on Opus, takes 2 s, leaves a PLAN.md.
        put("rig-a", CLAUDE_OPUS);
        fs::write(w.fake.join("sleep.key-rig-a"), "2").unwrap();
        fs::write(w.fake.join("plan.key-rig-a"), PLAN_OK).unwrap();
        // rig-b: pi on Opus, with the fixture crate.
        put("rig-b", &pi(1000, 400, 3000, 2000));
        write_crate_sources(&w.fake.join("src.key-rig-b"));
        // rig-c: pi on the coder model, whose solution takes a second.
        put("rig-c", &pi(500, 100, 200, 30));
        behave(&w, "rig-c", &format!("sleep 1; {DOUBLE}"));
        // rig-d: Claude Code on the coder model, whose binary fails the examples.
        put("rig-d", CLAUDE_CODER);
        behave(&w, "rig-d", WRONG_ON_EXAMPLES_42);
        // rig-e: pi on kimi-k3.
        put("rig-e", &pi(1000, 400, 3000, 500));
        // rig-f: Codex on GLM.
        put("rig-f", &codex(1000, 400, 100, 30));
        put("validator", VALIDATOR_STREAM);
        w.run_ok(&[]);
        w
    })
}

fn rows_of(text: &str) -> Vec<Value> {
    text.lines().filter(|l| !l.trim().is_empty()).map(|l| serde_json::from_str(l).expect("a row is JSON")).collect()
}

fn first_row(w: &World, rig: &str) -> Value {
    let rows = rows_of(&fs::read_to_string(w.af.join("records/puzzle.jsonl")).unwrap_or_default());
    rows.into_iter().find(|r| r["rig"] == rig).unwrap_or_else(|| panic!("no row for {rig} on puzzle.jsonl"))
}

fn committed_rows(w: &World) -> Vec<Value> {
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

fn committed_row(w: &World, rig: &str) -> Value {
    committed_rows(w)
        .into_iter()
        .find(|r| r["rig"] == rig && r["role"] == "solver")
        .unwrap_or_else(|| panic!("no committed row for {rig}"))
}

const STRINGS: &[&str] = &[
    "rig", "harness", "harness_version", "model", "provider", "effort", "controller", "controller_version", "language",
    "issue_kind", "issue_id", "role", "started_at", "ended_at", "mode",
];
const NUMBERS: &[&str] = &[
    "wall_seconds", "tokens_input", "tokens_cached", "tokens_cache_write", "tokens_output",
    "tokens_reasoning", "cost_usd", "tool_calls", "test_runs", "failed_builds", "failed_attempts", "build_seconds",
    "run_seconds", "lines_of_code",
];

fn assert_full_record(r: &Value) {
    for k in STRINGS {
        assert!(r[*k].is_string(), "{k} is a string in {r}");
    }
    for k in NUMBERS {
        assert!(r[*k].as_f64().is_some_and(|v| v >= 0.0), "{k} is a non-negative number in {r}");
    }
    // B-48: `model_seconds` is null where the harness reports no model time.
    assert!(
        r.get("model_seconds").is_some_and(|v| v.is_null() || v.as_f64().is_some_and(|v| v >= 0.0)),
        "model_seconds is null or a non-negative number in {r}"
    );
    for k in ["queue_wait_seconds", "answer", "verdict"] {
        assert!(r.get(k).is_some(), "{k} is a key of {r}");
    }
    assert!(r["queue_wait_seconds"].is_null() || r["queue_wait_seconds"].is_number());
    assert!(r["answer"].is_null() || r["answer"].is_string());
    assert!(r["verdict"].is_null() || r["verdict"].is_string());
    assert_eq!(r["issue_kind"], "puzzle");
    assert_eq!(r["language"], "rust");
    assert_eq!(r["mode"], "live");
    assert_eq!(r["controller"], controller::usage::CONTROLLER);
    assert_eq!(r["controller_version"], controller::VERSION);
    assert!(!r["issue_id"].as_str().unwrap().is_empty());
}

fn close(a: &Value, want: f64) -> bool {
    a.as_f64().is_some_and(|v| (v - want).abs() < 1e-9)
}

fn n(r: &Value, k: &str) -> u64 {
    r[k].as_u64().unwrap_or_else(|| panic!("{k} is a whole number in {r}"))
}

fn assert_tokens(r: &Value, input: u64, cached: u64, write: u64, output: u64, reasoning: u64) {
    assert_eq!(
        (n(r, "tokens_input"), n(r, "tokens_cached"), n(r, "tokens_cache_write"), n(r, "tokens_output"), n(r, "tokens_reasoning")),
        (input, cached, write, output, reasoning),
        "{r}"
    );
}

// ---- a row per harness ----------------------------------------------------------------------

#[test]
fn a_claude_code_solver_row_is_a_full_record_with_tokens_by_type() {
    let w = world();
    for r in [first_row(w, "rig-a"), committed_row(w, "rig-a")] {
        assert_full_record(&r);
        assert_eq!((r["harness"].as_str(), r["role"].as_str(), r["model"].as_str()), (Some("claude-code"), Some("solver"), Some("claude-opus-5-5")));
        assert_tokens(&r, 1200, 8000, 2000, 500, 0);
        assert_eq!(n(&r, "tool_calls"), 1);
    }
}

#[test]
fn a_pi_solver_row_is_a_full_record_with_tokens_by_type() {
    let w = world();
    for r in [first_row(w, "rig-b"), committed_row(w, "rig-b")] {
        assert_full_record(&r);
        assert_eq!(r["harness"], "pi");
        assert_tokens(&r, 1000, 3000, 2000, 400, 0);
        assert_eq!(n(&r, "tool_calls"), 1);
    }
}

#[test]
fn a_codex_solver_row_is_a_full_record_with_tokens_by_type() {
    let w = world();
    for r in [first_row(w, "rig-f"), committed_row(w, "rig-f")] {
        assert_full_record(&r);
        assert_eq!((r["harness"].as_str(), r["model"].as_str()), (Some("codex"), Some("glm-5.4")));
        assert_eq!((n(&r, "tokens_cached"), n(&r, "tokens_cache_write"), n(&r, "tokens_output"), n(&r, "tokens_reasoning")), (400, 0, 100, 30));
        assert!(matches!(n(&r, "tokens_input"), 1000 | 600), "{r}");
        assert_eq!(n(&r, "tool_calls"), 1);
    }
}

#[test]
fn the_validators_row_is_a_full_record_too() {
    let r = first_row(world(), "validator");
    assert_full_record(&r);
    assert_eq!((r["role"].as_str(), r["harness"].as_str(), r["model"].as_str()), (Some("validator"), Some("claude-code"), Some("claude-fable-5-2")));
    assert_tokens(&r, 1000, 4000, 800, 200, 0);
    assert!(close(&r["cost_usd"], VALIDATOR_COST), "{r}");
    assert!(close(&r["model_seconds"], 2.5), "{r}");
}

#[test]
fn every_seat_of_the_pass_has_a_full_row() {
    let w = world();
    let rows = rows_of(&fs::read_to_string(w.af.join("records/puzzle.jsonl")).unwrap());
    for name in ["validator", "rig-a", "rig-b", "rig-c", "rig-d", "rig-e", "rig-f"] {
        let r = rows.iter().find(|r| r["rig"] == name).unwrap_or_else(|| panic!("no row for {name}"));
        assert_full_record(r);
    }
}

// ---- cost -----------------------------------------------------------------------------------

#[test]
fn cost_is_priced_from_the_config_and_counts_cache_writes() {
    let w = world();
    let r = first_row(w, "rig-a");
    // Without the cache writes the same tokens would cost 0.0164 less 0.01; the stream says 99.
    assert!(close(&r["cost_usd"], CLAUDE_OPUS_COST), "claude-opus-5-5: {r}");
    let b = first_row(w, "rig-b");
    // 1000*4e-6 + 400*2e-5 + 3000*2e-7 + 2000*5e-6; pi says 77.
    assert!(close(&b["cost_usd"], 0.004 + 0.008 + 0.0006 + 0.01), "pi on Opus: {b}");
}

#[test]
fn a_local_model_costs_zero_whatever_the_harness_says() {
    let w = world();
    for rig in ["rig-c", "rig-d"] {
        let r = first_row(w, rig);
        assert_eq!(r["cost_usd"].as_f64(), Some(0.0), "{rig}: {r}");
    }
    assert_tokens(&first_row(w, "rig-c"), 500, 200, 30, 100, 0);
    assert_tokens(&first_row(w, "rig-d"), 700, 900, 50, 60, 0);
}

#[test]
fn an_ollama_model_is_priced_at_its_aliass_prices() {
    let r = first_row(world(), "rig-e");
    assert_tokens(&r, 1000, 3000, 500, 400, 0);
    // kimi-k3: 1000*3e-6 + 400*1.5e-5 + 3000*3e-7, and no price for cache writes.
    assert!(close(&r["cost_usd"], 0.003 + 0.006 + 0.0009), "{r}");
}

#[test]
fn a_codex_rows_cached_input_is_priced_once() {
    let r = first_row(world(), "rig-f");
    // glm-5.4: 600*1.4e-6 + 400*2.6e-7 + 100*4.4e-6.
    assert!(close(&r["cost_usd"], 0.00084 + 0.000104 + 0.00044), "{r}");
}

// ---- time -----------------------------------------------------------------------------------

fn utc_seconds(s: &str) -> f64 {
    let b = s.as_bytes();
    assert!(s.ends_with('Z') && b.len() >= 20 && b[10] == b'T', "{s} is RFC 3339 in UTC");
    let num = |a: usize, z: usize| s[a..z].parse::<i64>().unwrap();
    let (y, m, d) = (num(0, 4), num(5, 7), num(8, 10));
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * ((m + 9) % 12) + 2) / 5 + d - 1;
    let days = era * 146_097 + yoe * 365 + yoe / 4 - yoe / 100 + doy - 719_468;
    let frac: f64 = s[19..s.len() - 1].parse().unwrap_or(0.0);
    (days * 86_400 + num(11, 13) * 3600 + num(14, 16) * 60 + num(17, 19)) as f64 + frac
}

#[test]
fn wall_time_comes_from_the_runs_start_and_end() {
    let w = world();
    for r in [first_row(w, "rig-a"), committed_row(w, "rig-a")] {
        let (start, end) = (utc_seconds(r["started_at"].as_str().unwrap()), utc_seconds(r["ended_at"].as_str().unwrap()));
        let wall = r["wall_seconds"].as_f64().unwrap();
        assert!(end >= start, "{r}");
        assert!(wall >= 1.9, "the run took at least its 2 s sleep: {r}");
        assert!(wall < 120.0, "{r}");
        assert!((wall - (end - start)).abs() <= 1.5, "wall time is the end minus the start: {r}");
    }
}

#[test]
fn model_time_is_the_harnesss_own_figure_where_it_reports_one() {
    let w = world();
    assert!(close(&first_row(w, "rig-a")["model_seconds"], 4.2));
    assert!(close(&first_row(w, "rig-d")["model_seconds"], 1.5));
}

#[test]
fn solution_runtime_is_the_binarys_run_on_the_input() {
    let r = first_row(world(), "rig-c");
    let run = r["run_seconds"].as_f64().unwrap();
    assert!((0.9..60.0).contains(&run), "rig-c's solution sleeps a second: {r}");
}

// ---- lines of code --------------------------------------------------------------------------

#[test]
fn lines_of_code_are_the_crates_non_blank_lines_of_rust() {
    let w = world();
    assert_eq!(n(&first_row(w, "rig-b"), "lines_of_code"), CRATE_LINES);
    assert_eq!(n(&committed_row(w, "rig-b"), "lines_of_code"), CRATE_LINES);
    // The default crate is one line, `fn main() {}`.
    assert_eq!(n(&first_row(w, "rig-c"), "lines_of_code"), 1);
}

// ---- the puzzle's own fields ----------------------------------------------------------------

#[test]
fn the_puzzles_own_fields_stay_beside_the_records() {
    let w = world();
    for r in [first_row(w, "rig-a"), committed_row(w, "rig-a")] {
        assert_eq!(r["kind"], "puzzle");
        // B-59: rig-a, rig-b, rig-c and rig-d print the same answer, so every line goes by consensus.
        assert_eq!(r["gate_path"], "consensus");
        assert_eq!(r["failed_examples"], json!([]));
        assert!(r["red_first"].is_boolean() && r["plan_first"].is_boolean(), "{r}");
        assert_eq!(r["principle"], "doubling");
        assert_eq!(r["category"], "number theory");
        assert_full_record(&r);
    }
}

#[test]
fn a_rig_that_failed_the_examples_keeps_them_beside_a_full_record() {
    let r = first_row(world(), "rig-d");
    assert_full_record(&r);
    // B-59: rig-d's answer agrees with rig-a's, so it goes by consensus though it fails the examples.
    assert_eq!(r["gate_path"], "consensus", "{r}");
    assert!(r["failed_examples"].as_array().is_some_and(|a| !a.is_empty()), "{r}");
    assert_eq!(r["red_first"], json!(false));
}
