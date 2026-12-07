//! Acceptance tests for B-44, controller side (docs/plan.md#prompt-layers): every seat's prompt is
//! built from four layers kept in `prompts/`, each passed through its harness's channel, with
//! four hashes in each record row and one recipe for every solver of a part.
//! Standard library, `factory-core`, `serde_json` and `controller`; the real `controller` binary
//! runs a pass against a fake `gh` and `docker` and real `git`, as in B-43. The tests write their
//! own `prompts/` tree with marker text into the controller's working directory and `$AF_HOME`
//! (the same directory), so the controller reads the layers from `prompts/` there.
//!
//! API fixed by these tests:
//!
//! * Workspaces. A solver seat's `AGENTS.md` and `CLAUDE.md` are byte-identical and hold
//!   `prompts/recipe/plan.md` followed directly by `prompts/recipe/build.md`; the validator's
//!   hold `prompts/recipe/validator.md` exactly.
//! * Channels. In the rig container's argv, Claude Code gets its adapters through
//!   `--append-system-prompt-file <path>` (the path is readable through the container's mounts),
//!   pi through `--append-system-prompt <text>`, and Codex through `-c developer_instructions=<text>`
//!   (a TOML string, quoted or not). The harness adapter comes before the model adapter, in one
//!   append or two. An empty adapter adds no text, and when both are empty no flag at all.
//! * Settings. From `prompts/model/<model>.toml`: Claude Code's `effort` is `--effort <v>`, pi's
//!   `thinking` is `--thinking <v>`, and Codex's `model_reasoning_effort` and
//!   `model_context_window` are `-c <key>=<value>`. An absent key passes nothing.
//! * The user prompt, on stdin as before, is `prompts/user/<harness>.md` (the validator's is
//!   `prompts/user/validator.md`) with `{year}`, `{day}` (no padding), `{part}` and `{feedback}`
//!   filled; `{year}` is a dry run's year, and `{feedback}` holds the rejected answers after a
//!   rejection and is empty otherwise.
//! * Rows in `$AF_HOME/records/puzzle.jsonl` and on the pushed branches carry `recipe_sha256`,
//!   `harness_adapter_sha256`, `model_adapter_sha256` and `user_template_sha256`, 64 lowercase
//!   hex characters each. The recipe's is the SHA-256 of the recipe bytes as written to the
//!   workspace, the harness adapter's and the user template's of their files' bytes, and the model
//!   adapter's of its `.md` and its settings: it changes when either changes.
//! * `controller::prompts::recipe_mismatch(hashes: &[&str]) -> bool` is true when the recipe
//!   hashes of the solver seats on one part are not all equal; the controller records it on the part.

#![allow(dead_code)]

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::OnceLock;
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
ws=; sol=; cs=; pz=; key=; nonet=0; prev=; mounts=
for a in "$@"; do
  case "$a" in
    *dst=/work*) ws=${a#*src=}; ws=${ws%%,*};;
    *dst=/solution*) sol=${a#*src=}; sol=${sol%%,*};;
    *dst=/case*) cs=${a#*src=}; cs=${cs%%,*};;
    *dst=/puzzle*) pz=${a#*src=}; pz=${pz%%,*};;
    *_API_KEY=*) key=${a#*=};;
  esac
  case "$prev" in
    --mount) s=${a#*src=}; s=${s%%,*}; d=${a#*dst=}; d=${d%%,*}; mounts="$mounts $s|$d";;
    -v|--volume) s=${a%%:*}; d=${a#*:}; d=${d%%:*}; mounts="$mounts $s|$d";;
  esac
  [ "$prev" = "--network" ] && [ "$a" = none ] && nonet=1
  prev=$a
done

if [ -n "$sol" ] && [ -n "$cs" ]; then
  echo "SOLVE nonet=$nonet $*" >> $F/solve.log
  cd "$cs" || exit 125
  FAKE_IN_DOCKER=1 "$sol" < input.txt
  exit $?
fi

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

[ -n "$key" ] && [ -n "$ws" ] || exit 4
mkdir -p $F/prompts $F/argv $F/appfile
# The argv, NUL-separated, and a copy of each file given to --append-system-prompt-file, read
# through the container's mounts.
for a in "$@"; do printf '%s\0' "$a"; done > $F/argv/$key.$$
resolve() {
  p=$1
  for m in $mounts; do
    src=${m%%|*}; dst=${m##*|}
    case "$p" in
      "$dst") echo "$src"; return;;
      "$dst"/*) echo "$src${p#$dst}"; return;;
    esac
  done
  echo "$p"
}
n=0; prev=
for a in "$@"; do
  p=
  [ "$prev" = "--append-system-prompt-file" ] && p=$a
  case "$a" in --append-system-prompt-file=*) p=${a#*=};; esac
  if [ -n "$p" ]; then
    n=$((n + 1))
    f=$(resolve "$p")
    if [ -f "$f" ]; then cp "$f" "$F/appfile/$key.$$.$n"; else echo "UNREADABLE $key $p" >> $F/rigs.log; fi
  fi
  prev=$a
done
cat > $F/prompts/$key.$$
case "$key" in key-validator) role=validator;; *) role=solver;; esac
echo "RIG $key $role" >> $F/rigs.log
if ! grep -q "Double the number" "$pz/puzzle.md" 2>/dev/null; then echo "NOPUZZLE $key" >> $F/rigs.log; exit 3; fi
mkdir -p $F/contracts
for f in CLAUDE.md AGENTS.md; do
  [ -f "$ws/$f" ] && cp "$ws/$f" "$F/contracts/$key.$f"
done
printf '%s\n' '{"type":"system","subtype":"init"}'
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
  { echo '#!/bin/sh'; echo 'read n < input.txt; echo $((n * 2))'; } > "$sol"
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



// ---- the prompts/ tree under test ---------------------------------------------------------------

#[derive(Clone)]
struct Variant {
    /// Every harness and model adapter empty, and no setting set.
    empty: bool,
    /// Appended to `recipe/build.md`.
    build_tail: &'static str,
    opus_md: &'static str,
    glm_window: u32,
}

const BASE: Variant = Variant { empty: false, build_tail: "", opus_md: "MODEL-OPUS: keep answers short.\n", glm_window: 200000 };

fn put(root: &Path, rel: &str, text: &str) {
    let p = root.join(rel);
    fs::create_dir_all(p.parent().unwrap()).unwrap();
    fs::write(p, text).unwrap();
}

const PLAN_HALF: &str = "RECIPE-PLAN-HALF: design before code.\n";
const BUILD_HALF: &str = "RECIPE-BUILD-HALF: then build test first.\n";
const VALIDATOR_RECIPE: &str = "RECIPE-VALIDATOR: copy the examples.\n";

fn harness_md(h: &str) -> String {
    format!("HARNESS-{}: work the {h} way.\n", h.to_uppercase())
}

fn user_md(h: &str) -> String {
    format!("USER-{} year={{year}} day={{day}} part={{part}} fb=<{{feedback}}>\n", h.to_uppercase())
}

fn install(w: &World, v: &Variant) {
    for root in [w.af.clone()] {
        put(&root, "prompts/recipe/plan.md", PLAN_HALF);
        put(&root, "prompts/recipe/build.md", &format!("{BUILD_HALF}{}", v.build_tail));
        put(&root, "prompts/recipe/validator.md", VALIDATOR_RECIPE);
        for h in ["claude-code", "pi", "codex"] {
            put(&root, &format!("prompts/harness/{h}.md"), &if v.empty { String::new() } else { harness_md(h) });
            put(&root, &format!("prompts/user/{h}.md"), &user_md(h));
        }
        put(&root, "prompts/user/validator.md", &user_md("validator"));
        let md = |text: &str| if v.empty { String::new() } else { text.to_string() };
        put(&root, "prompts/model/claude-opus-5-5.md", &md(v.opus_md));
        put(&root, "prompts/model/claude-sonnet-5-5.md", &md("MODEL-SONNET: validate.\n"));
        put(&root, "prompts/model/coder.md", &md("MODEL-CODER: small steps.\n"));
        put(&root, "prompts/model/glm-5.4.md", &md("MODEL-GLM: be explicit.\n"));
        put(&root, "prompts/model/kimi-k3.md", "");
        let tables = |cc: &str, pi: &str, codex: &str| {
            if v.empty {
                "[claude-code]\n[pi]\n[codex]\n".to_string()
            } else {
                format!("[claude-code]\n{cc}[pi]\n{pi}[codex]\n{codex}")
            }
        };
        put(&root, "prompts/model/claude-opus-5-5.toml", &tables("effort = \"high\"\n", "thinking = \"medium\"\n", ""));
        put(&root, "prompts/model/claude-sonnet-5-5.toml", &tables("effort = \"medium\"\n", "", ""));
        put(&root, "prompts/model/coder.toml", &tables("", "", ""));
        put(&root, "prompts/model/kimi-k3.toml", &tables("", "thinking = \"low\"\n", ""));
        put(
            &root,
            "prompts/model/glm-5.4.toml",
            &tables("", "", &format!("model_reasoning_effort = \"low\"\nmodel_context_window = {}\n", v.glm_window)),
        );
    }
}

fn world(name: &str, v: &Variant) -> World {
    let mut w = World::new(name);
    install(&w, v);
    puzzle_issue_open(&mut w);
    w
}

fn baseline() -> &'static World {
    static W: OnceLock<World> = OnceLock::new();
    W.get_or_init(|| {
        let w = world("b44-base", &BASE);
        w.run_ok(&[]);
        w
    })
}

fn empty_world() -> &'static World {
    static W: OnceLock<World> = OnceLock::new();
    W.get_or_init(|| {
        let w = world("b44-empty", &Variant { empty: true, ..BASE });
        w.run_ok(&[]);
        w
    })
}

fn changed_world() -> &'static World {
    static W: OnceLock<World> = OnceLock::new();
    W.get_or_init(|| {
        let v = Variant { build_tail: "A changed line.\n", opus_md: "MODEL-OPUS: a changed adapter.\n", glm_window: 400000, ..BASE };
        let w = world("b44-changed", &v);
        w.run_ok(&[]);
        w
    })
}

// ---- reading what the fake docker saw -----------------------------------------------------------

struct Start {
    argv: Vec<String>,
    appended_files: Vec<String>,
    prompt: String,
}

fn starts(w: &World, key: &str) -> Vec<Start> {
    let dir = w.fake.join("argv");
    let mut names: Vec<String> = fs::read_dir(&dir)
        .map(|d| d.filter_map(|e| e.ok()).map(|e| e.file_name().to_string_lossy().to_string()).collect())
        .unwrap_or_default();
    names.sort();
    names
        .into_iter()
        .filter(|n| n.strip_prefix(key).is_some_and(|r| r.starts_with('.')))
        .map(|n| {
            let raw = fs::read(dir.join(&n)).unwrap();
            let argv = raw.split(|b| *b == 0).filter(|s| !s.is_empty()).map(|s| String::from_utf8_lossy(s).to_string()).collect();
            let mut appended_files = Vec::new();
            for i in 1.. {
                match fs::read_to_string(w.fake.join(format!("appfile/{n}.{i}"))) {
                    Ok(t) => appended_files.push(t),
                    Err(_) => break,
                }
            }
            let prompt = fs::read_to_string(w.fake.join(format!("prompts/{n}"))).unwrap_or_default();
            Start { argv, appended_files, prompt }
        })
        .collect()
}

fn only_start(w: &World, rig: &str) -> Start {
    let mut s = starts(w, &format!("key-{rig}"));
    assert_eq!(s.len(), 1, "{rig} started once");
    s.remove(0)
}

/// The value of `flag`, as `flag value` or `flag=value`, each time it appears.
fn flag_values(argv: &[String], flag: &str) -> Vec<String> {
    let mut out = Vec::new();
    for (i, a) in argv.iter().enumerate() {
        if a == flag {
            if let Some(v) = argv.get(i + 1) {
                out.push(v.clone());
            }
        } else if let Some(v) = a.strip_prefix(&format!("{flag}=")) {
            out.push(v.to_string());
        }
    }
    out
}

fn has_flag(argv: &[String], flag: &str) -> bool {
    argv.iter().any(|a| a == flag || a.starts_with(&format!("{flag}=")))
}

fn unquote(v: &str) -> String {
    for q in ["\"\"\"", "'''"] {
        if let Some(r) = v.strip_prefix(q).and_then(|r| r.strip_suffix(q)) {
            return r.to_string();
        }
    }
    if let Some(r) = v.strip_prefix('"').and_then(|r| r.strip_suffix('"')) {
        return r.replace("\\n", "\n").replace("\\t", "\t").replace("\\\"", "\"").replace("\\\\", "\\");
    }
    if let Some(r) = v.strip_prefix('\'').and_then(|r| r.strip_suffix('\'')) {
        return r.to_string();
    }
    v.to_string()
}

/// `-c key=value` overrides for one key.
fn codex_overrides(argv: &[String], key: &str) -> Vec<String> {
    let mut out = Vec::new();
    for flag in ["-c", "--config"] {
        for v in flag_values(argv, flag) {
            if let Some(r) = v.strip_prefix(&format!("{key}=")) {
                out.push(r.to_string());
            }
        }
    }
    out
}

/// The texts appended to the harness's system prompt, in argv order, through the harness's channel.
fn appended(harness: &str, s: &Start) -> Vec<String> {
    match harness {
        "claude-code" => s.appended_files.clone(),
        "pi" => flag_values(&s.argv, "--append-system-prompt"),
        "codex" => codex_overrides(&s.argv, "developer_instructions").iter().map(|v| unquote(v)).collect(),
        other => panic!("{other}"),
    }
}

fn rig_harness(rig: &str) -> String {
    let text = local_rigs(&fs::read_to_string(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/rigs.toml")).unwrap());
    RigConfig::parse(&text).unwrap().rigs.into_iter().find(|r| r.name == rig).unwrap().harness
}

// ---- adapters and settings through each harness's channel ---------------------------------------

#[test]
fn each_harness_gets_its_harness_then_model_adapter_through_its_own_channel() {
    let w = baseline();
    let want = [
        ("rig-a", "HARNESS-CLAUDE-CODE", Some("MODEL-OPUS")),
        ("rig-b", "HARNESS-PI", Some("MODEL-OPUS")),
        ("rig-c", "HARNESS-PI", Some("MODEL-CODER")),
        ("rig-d", "HARNESS-CLAUDE-CODE", Some("MODEL-CODER")),
        ("rig-e", "HARNESS-PI", None),
        ("rig-f", "HARNESS-CODEX", Some("MODEL-GLM")),
    ];
    assert!(!w.log("rigs.log").contains("UNREADABLE"), "{}", w.log("rigs.log"));
    for (rig, harness_marker, model_marker) in want {
        let s = only_start(w, rig);
        let h = rig_harness(rig);
        let text = appended(&h, &s).join("\n");
        let at = text.find(harness_marker).unwrap_or_else(|| panic!("{rig}: no {harness_marker} in {text:?}; argv {:?}", s.argv));
        if let Some(m) = model_marker {
            let m_at = text.find(m).unwrap_or_else(|| panic!("{rig}: no {m} in {text:?}"));
            assert!(at < m_at, "{rig}: the harness adapter comes before the model adapter: {text:?}");
        }
        // Not the other harnesses' channels, and not the harness's own channel for something else.
        if h != "claude-code" {
            assert!(!has_flag(&s.argv, "--append-system-prompt-file"), "{rig}");
        }
        if h != "pi" {
            assert!(!has_flag(&s.argv, "--append-system-prompt"), "{rig}");
        }
        if h != "codex" {
            assert!(codex_overrides(&s.argv, "developer_instructions").is_empty(), "{rig}");
        }
    }
}

#[test]
fn the_models_settings_become_the_harnesss_flags_or_overrides() {
    let w = baseline();
    let a = only_start(w, "rig-a");
    assert_eq!(flag_values(&a.argv, "--effort"), ["high"], "{:?}", a.argv);
    assert!(!has_flag(&a.argv, "--thinking"));
    let b = only_start(w, "rig-b");
    assert_eq!(flag_values(&b.argv, "--thinking"), ["medium"], "{:?}", b.argv);
    assert!(!has_flag(&b.argv, "--effort"));
    let e = only_start(w, "rig-e");
    assert_eq!(flag_values(&e.argv, "--thinking"), ["low"], "{:?}", e.argv);
    let f = only_start(w, "rig-f");
    let effort: Vec<String> = codex_overrides(&f.argv, "model_reasoning_effort").iter().map(|v| unquote(v)).collect();
    assert_eq!(effort, ["low"], "{:?}", f.argv);
    assert_eq!(codex_overrides(&f.argv, "model_context_window"), ["200000"], "{:?}", f.argv);
    assert!(!has_flag(&f.argv, "--effort") && !has_flag(&f.argv, "--thinking"));
}

#[test]
fn an_empty_adapter_appends_nothing_and_an_absent_setting_passes_nothing() {
    let w = baseline();
    // kimi-k3's adapter is empty: only the harness adapter is appended.
    let e = only_start(w, "rig-e");
    let texts = appended("pi", &e);
    assert_eq!(texts.len(), 1, "{texts:?}");
    assert!(texts[0].contains("HARNESS-PI") && !texts[0].contains("MODEL-"), "{texts:?}");
    // coder's settings tables are empty in every harness.
    let c = only_start(w, "rig-c");
    assert!(!has_flag(&c.argv, "--thinking") && !has_flag(&c.argv, "--effort"), "{:?}", c.argv);
    let d = only_start(w, "rig-d");
    assert!(!has_flag(&d.argv, "--thinking") && !has_flag(&d.argv, "--effort"), "{:?}", d.argv);
    // glm-5.4 sets no `effort` or `thinking`, and the Codex rig gets no other override of its own.
    let f = only_start(w, "rig-f");
    assert!(codex_overrides(&f.argv, "model_verbosity").is_empty());
}

#[test]
fn with_every_adapter_and_setting_empty_no_flag_is_passed_at_all() {
    let w = empty_world();
    for rig in rig_names() {
        let s = only_start(w, &rig);
        assert!(!has_flag(&s.argv, "--append-system-prompt-file"), "{rig}: {:?}", s.argv);
        assert!(!has_flag(&s.argv, "--append-system-prompt"), "{rig}: {:?}", s.argv);
        assert!(!has_flag(&s.argv, "--effort") && !has_flag(&s.argv, "--thinking"), "{rig}: {:?}", s.argv);
        for key in ["developer_instructions", "model_reasoning_effort", "model_context_window"] {
            assert!(codex_overrides(&s.argv, key).is_empty(), "{rig}: {key} in {:?}", s.argv);
        }
        assert!(s.appended_files.is_empty(), "{rig}");
        assert!(s.prompt.starts_with("USER-"), "{rig}: the user template is still rendered: {}", s.prompt);
    }
}

// ---- the recipe in the workspace ----------------------------------------------------------------

#[test]
fn every_solver_gets_the_same_agents_and_claude_md_holding_plan_then_build() {
    let w = baseline();
    let want = format!("{PLAN_HALF}{BUILD_HALF}");
    for rig in rig_names() {
        let key = format!("key-{rig}");
        let claude = fs::read_to_string(w.fake.join(format!("contracts/{key}.CLAUDE.md"))).unwrap_or_else(|e| panic!("{rig}: {e}"));
        let agents = fs::read(w.fake.join(format!("contracts/{key}.AGENTS.md"))).unwrap_or_else(|e| panic!("{rig}: {e}"));
        assert_eq!(claude.as_bytes(), agents.as_slice(), "{rig}: identical bytes");
        assert_eq!(claude, want, "{rig}: recipe/plan.md then recipe/build.md");
    }
}

#[test]
fn the_validator_gets_the_validator_recipe() {
    let w = baseline();
    for f in ["CLAUDE.md", "AGENTS.md"] {
        let t = fs::read_to_string(w.fake.join(format!("contracts/key-validator.{f}"))).unwrap();
        assert_eq!(t, VALIDATOR_RECIPE, "{f}");
    }
}

// ---- the user template --------------------------------------------------------------------------

#[test]
fn the_user_template_is_rendered_with_year_day_part_and_an_empty_feedback() {
    let w = baseline();
    for rig in rig_names() {
        let s = only_start(w, &rig);
        let h = rig_harness(&rig);
        assert_eq!(s.prompt.trim_end(), format!("USER-{} year=2026 day=5 part=1 fb=<>", h.to_uppercase()), "{rig}");
    }
    let v = only_start(w, "validator");
    assert_eq!(v.prompt.trim_end(), "USER-VALIDATOR year=2026 day=5 part=1 fb=<>");
}

#[test]
fn a_dry_runs_year_fills_the_template() {
    let mut w = World::new("b44-dry");
    install(&w, &BASE);
    // The dry run's input lives on the data repo's main.
    let clone = w.root.join("dry-clone");
    git(&w.root, &["clone", "-q", &w.data_bare().display().to_string(), &clone.display().to_string()]);
    fs::create_dir_all(clone.join("dryrun/2023/day-05")).unwrap();
    fs::write(clone.join("dryrun/2023/day-05/input.txt"), "21\n").unwrap();
    git(&clone, &["add", "-A"]);
    git(&clone, &["commit", "-q", "-m", "dry input"]);
    git(&clone, &["push", "-q", "origin", "HEAD:main"]);
    let body = PuzzleIssue {
        day: 5,
        part: 1,
        input: "dryrun/2023/day-05/input.txt".into(),
        url: "https://adventofcode.com/2023/day/5".into(),
        text: PUZZLE_TEXT.into(),
    }
    .render_dry_run();
    w.add_issue(DATA, 12, HASAMI, "OPEN", "puzzle", "Dry run 2023, day 5, part 1", &body);
    w.run_ok(&[]);
    for rig in rig_names() {
        let s = only_start(&w, &rig);
        assert!(s.prompt.contains("year=2023 day=5 part=1"), "{rig}: {}", s.prompt);
        assert!(!s.prompt.contains("2026"), "{rig}: {}", s.prompt);
    }
}

#[test]
fn feedback_holds_the_rejected_answers_after_a_rejection() {
    let mut w = world("b44-feedback", &BASE);
    seed_rejection(&mut w, "rig-a", "41", "too-low");
    w.run_ok(&[]);
    let all = starts(&w, "key-rig-a");
    assert!(!all.is_empty());
    for s in &all {
        let fb = s.prompt.split("fb=<").nth(1).and_then(|r| r.split('>').next()).unwrap_or_else(|| panic!("{}", s.prompt));
        assert!(fb.contains("41"), "the rejected answer is in the feedback: {}", s.prompt);
        assert!(!s.prompt.contains("{feedback}") && !s.prompt.contains("{year}"), "{}", s.prompt);
    }
}

// ---- the four hashes ----------------------------------------------------------------------------

fn sha256(data: &[u8]) -> String {
    const K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5, 0xd807aa98, 0x12835b01,
        0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc,
        0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147,
        0x06ca6351, 0x14292967, 0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85,
        0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070, 0x19a4c116, 0x1e376c08,
        0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3, 0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208,
        0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
    ];
    let mut h: [u32; 8] =
        [0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab, 0x5be0cd19];
    let mut msg = data.to_vec();
    msg.push(0x80);
    while msg.len() % 64 != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&((data.len() as u64) * 8).to_be_bytes());
    for chunk in msg.chunks(64) {
        let mut w = [0u32; 64];
        for i in 0..16 {
            w[i] = u32::from_be_bytes([chunk[4 * i], chunk[4 * i + 1], chunk[4 * i + 2], chunk[4 * i + 3]]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16].wrapping_add(s0).wrapping_add(w[i - 7]).wrapping_add(s1);
        }
        let mut v = h;
        for i in 0..64 {
            let s1 = v[4].rotate_right(6) ^ v[4].rotate_right(11) ^ v[4].rotate_right(25);
            let ch = (v[4] & v[5]) ^ (!v[4] & v[6]);
            let t1 = v[7].wrapping_add(s1).wrapping_add(ch).wrapping_add(K[i]).wrapping_add(w[i]);
            let s0 = v[0].rotate_right(2) ^ v[0].rotate_right(13) ^ v[0].rotate_right(22);
            let maj = (v[0] & v[1]) ^ (v[0] & v[2]) ^ (v[1] & v[2]);
            let t2 = s0.wrapping_add(maj);
            v = [t1.wrapping_add(t2), v[0], v[1], v[2], v[3].wrapping_add(t1), v[4], v[5], v[6]];
        }
        for i in 0..8 {
            h[i] = h[i].wrapping_add(v[i]);
        }
    }
    h.iter().map(|x| format!("{x:08x}")).collect()
}

#[test]
fn the_hash_helper_is_sha_256() {
    assert_eq!(sha256(b""), "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855");
    assert_eq!(sha256(b"abc"), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
}

fn is_hex64(s: &str) -> bool {
    s.len() == 64 && s.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

fn field(row: &serde_json::Value, key: &str) -> String {
    row[key].as_str().unwrap_or_else(|| panic!("{key} is a string in {row}")).to_string()
}

/// A rig's solver rows: the one in `puzzle.jsonl`, and the one on its pushed branch.
fn solver_rows(w: &World, rig: &str) -> Vec<serde_json::Value> {
    let mut rows: Vec<_> = puzzle_rows(w).into_iter().filter(|r| r["rig"] == rig && r["role"] == "solver").collect();
    assert!(!rows.is_empty(), "{rig} has a row");
    rows.push(committed_row_of(w, rig));
    rows
}

#[test]
fn each_solver_row_holds_the_four_hashes_of_the_layers_it_ran_with() {
    let w = baseline();
    let recipe = sha256(format!("{PLAN_HALF}{BUILD_HALF}").as_bytes());
    for rig in rig_names() {
        let h = rig_harness(&rig);
        for row in solver_rows(w, &rig) {
            assert_eq!(field(&row, "recipe_sha256"), recipe, "{rig}");
            assert_eq!(field(&row, "harness_adapter_sha256"), sha256(harness_md(&h).as_bytes()), "{rig}");
            assert_eq!(field(&row, "user_template_sha256"), sha256(user_md(&h).as_bytes()), "{rig}");
            assert!(is_hex64(&field(&row, "model_adapter_sha256")), "{rig}: {row}");
        }
    }
}

#[test]
fn the_validators_row_holds_the_hashes_of_the_validator_layers() {
    let w = baseline();
    let rows: Vec<_> = puzzle_rows(w).into_iter().filter(|r| r["role"] == "validator").collect();
    assert!(!rows.is_empty(), "the validator has a row");
    for row in rows {
        assert_eq!(field(&row, "recipe_sha256"), sha256(VALIDATOR_RECIPE.as_bytes()));
        assert_eq!(field(&row, "harness_adapter_sha256"), sha256(harness_md("claude-code").as_bytes()));
        assert_eq!(field(&row, "user_template_sha256"), sha256(user_md("validator").as_bytes()));
        assert!(is_hex64(&field(&row, "model_adapter_sha256")), "{row}");
    }
}

#[test]
fn every_solver_of_a_part_has_the_same_recipe_hash() {
    let w = baseline();
    let hashes: Vec<String> = rig_names().iter().flat_map(|r| solver_rows(w, r)).map(|r| field(&r, "recipe_sha256")).collect();
    assert!(hashes.len() >= 6);
    assert!(hashes.windows(2).all(|p| p[0] == p[1]), "{hashes:?}");
}

#[test]
fn a_changed_layer_changes_its_hash_and_only_its_hash() {
    let (base, changed) = (baseline(), changed_world());
    let one = |w: &World, rig: &str, key: &str| field(&solver_rows(w, rig)[0], key);
    // The recipe changed for everyone.
    for rig in rig_names() {
        assert_ne!(one(base, &rig, "recipe_sha256"), one(changed, &rig, "recipe_sha256"), "{rig}");
        assert_eq!(one(base, &rig, "harness_adapter_sha256"), one(changed, &rig, "harness_adapter_sha256"), "{rig}");
        assert_eq!(one(base, &rig, "user_template_sha256"), one(changed, &rig, "user_template_sha256"), "{rig}");
    }
    // The opus adapter's text changed.
    for rig in ["rig-a", "rig-b"] {
        assert_ne!(one(base, rig, "model_adapter_sha256"), one(changed, rig, "model_adapter_sha256"), "{rig}");
    }
    // glm-5.4's settings changed and its text did not: the hash covers the settings.
    assert_ne!(one(base, "rig-f", "model_adapter_sha256"), one(changed, "rig-f", "model_adapter_sha256"));
    // coder's files did not change.
    for rig in ["rig-c", "rig-d"] {
        assert_eq!(one(base, rig, "model_adapter_sha256"), one(changed, rig, "model_adapter_sha256"), "{rig}");
    }
    // The changed settings reached the flag.
    assert_eq!(codex_overrides(&only_start(changed, "rig-f").argv, "model_context_window"), ["400000"]);
}

#[test]
fn two_seats_on_one_part_with_different_recipes_are_a_mismatch() {
    use controller::prompts::recipe_mismatch;
    let a = sha256(b"recipe one");
    let b = sha256(b"recipe two");
    assert!(!recipe_mismatch(&[]));
    assert!(!recipe_mismatch(&[&a]));
    assert!(!recipe_mismatch(&[&a, &a, &a]));
    assert!(recipe_mismatch(&[&a, &b]));
    assert!(recipe_mismatch(&[&a, &a, &b]));
}
