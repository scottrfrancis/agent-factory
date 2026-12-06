//! Acceptance tests for B-54, pass side (docs/plan.md#line-g-on-bladerunner14): the real
//! `controller` binary runs a pass against a fake `gh` and `docker` and real `git`, as in B-48,
//! with a rig on the `omp` harness. The fakes are B-48's. The recorded omp stream is
//! `tests/fixtures/omp-two-tools.jsonl`, with made-up tasks. The puzzle: "double the number".
//!
//! Contracts fixed by these tests:
//!
//! * The pass reads an omp rig's version with `docker run ... <image> omp --version`, which
//!   prints `omp/19.1.1`, and the row's `harness_version` is `19.1.1`.
//! * The row of an omp run holds the stream's tokens, tool calls and `model_seconds`.
//! * The stream pushed to the data repo leaves out every `message_update` event, as for pi,
//!   and keeps every other line, byte for byte and in order. The host keeps the full stream.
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
  pr)
    case "$verb" in
      create)
        head=; prev=
        for a in "$@"; do [ "$prev" = --head ] && head=$a; prev=$a; done
        [ "$bodyfile" = "-" ] && cat > /dev/null
        echo "$*" >> $F/pr.log
        k=$(( $(wc -l < $F/pr.map 2>/dev/null || echo 0) + 1 ))
        echo "$k $head" >> $F/pr.map
        echo "https://github.com/scottrfrancis/$repo/pull/$k";;
      merge)
        target=$2
        k=${target##*/}
        head=$(awk -v k="$k" '$1==k {print $2}' $F/pr.map 2>/dev/null)
        [ -n "$head" ] || head=$target
        echo "pr merge $*" >> $F/pr.log
        squash=0
        for a in "$@"; do [ "$a" = --squash ] && squash=1; done
        t=$F/mergework; rm -rf $t
        git clone -q "__REMOTES__/$repo.git" $t || exit 1
        cd $t || exit 1
        export GIT_CONFIG_GLOBAL=/dev/null
        if [ $squash = 1 ]; then
          git merge -q --squash "origin/$head" || exit 1
          git -c user.name=gh -c user.email=gh@x.invalid commit -q -m "merge $head" || true
        else
          git -c user.name=gh -c user.email=gh@x.invalid merge -q --no-ff -m "merge $head" "origin/$head" || exit 1
        fi
        git push -q origin HEAD:main || exit 1
        echo "$k" >> $F/pr.merged;;
      list)
        head=; prev=
        for a in "$@"; do [ "$prev" = --head ] && head=$a; prev=$a; done
        out=
        while read k h; do
          [ -n "$head" ] && [ "$h" != "$head" ] && continue
          st=OPEN; grep -qx "$k" $F/pr.merged 2>/dev/null && st=MERGED
          j="{\"number\":$k,\"url\":\"https://github.com/scottrfrancis/$repo/pull/$k\",\"state\":\"$st\",\"headRefName\":\"$h\"}"
          out=${out:+$out,}$j
        done < $F/pr.map 2>/dev/null
        printf '[%s]\n' "$out";;
      *) echo "$*" >> $F/gh-unknown.log; exit 1;;
    esac;;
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
# `docker run ... IMAGE HARNESS --version`: the pass's version read.
last=; before=
for a in "$@"; do before=$last; last=$a; done
if [ "$last" = "--version" ]; then
  echo "VERSION $before" >> $F/version.log
  [ -f "$F/version.$before.out" ] && cat "$F/version.$before.out"
  [ -f "$F/version.$before.err" ] && cat "$F/version.$before.err" >&2
  exit 0
fi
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
# The workspace as the rig finds it.
rm -rf "$F/ws.$key"; mkdir -p "$F/ws.$key"
cp -R "$ws/." "$F/ws.$key/" 2>/dev/null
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
  [ -f "$F/marker.$key" ] && cp "$F/marker.$key" "$ws/day05/src/marker.rs"
  [ -f "$F/extra.$key" ] && . "$F/extra.$key"
  printf 'target/\n' > "$ws/.gitignore"
  sol="$ws/solution.sh"
  { echo '#!/bin/sh'; echo '[ -n "$FAKE_IN_DOCKER" ] || echo host >> __F__/host-ran'; } > "$sol"
  if [ -f "$F/sol.$key" ]; then cat "$F/sol.$key" >> "$sol"
  else echo 'read n < input.txt; echo $((n * 2))' >> "$sol"; fi
  chmod +x "$sol"
fi
if [ -f "$F/slow.$key" ]; then
  sleep 3
  c=$(grep -c "merge" "$F/pr.log" 2>/dev/null); echo "${c:-0}" > "$F/during.$key"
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
        let root = std::env::temp_dir().join(format!("b31-{}-{}-{name}", std::process::id(), N.fetch_add(1, Ordering::SeqCst)));
        let _ = fs::remove_dir_all(&root);
        let (fake, home, af, remotes) =
            (root.join("fake"), root.join("home"), root.join("af"), root.join("remotes"));
        for d in [&fake, &home, &af, &remotes, &fake.join("bin"), &fake.join("gh"), &home.join(".config/agent-factory"), &af.join("config")] {
            fs::create_dir_all(d).unwrap();
        }
        script(&fake.join("bin/gh"), FAKE_GH, &fake, &remotes);
        script(&fake.join("bin/docker"), FAKE_DOCKER, &fake, &remotes);

        // The two repositories GitHub would hold.
        let rigs_toml = RIGS.to_string();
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

/// These tests script three rigs, so they carry their own rig list and run the controller from
/// the world's AF_HOME, where it finds this list. A rig added to config/rigs.toml changes nothing.
const RIGS: &str = "{
  rigs = {
    rig-om = { harness = \"omp\", model = \"qwen3.6-35b-a3b-mtp\", provider = \"llama\" },
    rig-pi = { harness = \"pi\", model = \"claude-opus-5-5\", provider = \"anthropic\" },
  },
}
";

fn rig_names() -> Vec<String> {
    RigConfig::parse(RIGS).unwrap().rigs.into_iter().map(|r| r.name).collect()
}


fn rig_starts(w: &World) -> Vec<String> {
    w.log("rigs.log")
        .lines()
        .filter_map(|l| l.strip_prefix("RIG "))
        .map(|l| l.split_whitespace().next().unwrap().to_string())
        .collect()
}

// ---- helpers --------------------------------------------------------------------------------

const EXPLAINER: [&str; 2] = ["DECISION.md", "README.md"];

fn part_issue(w: &mut World, number: u64, part: u8) {
    let body = PuzzleIssue {
        day: 5,
        part,
        input: "2026/day-05/input.txt".into(),
        url: "https://adventofcode.com/2026/day/5".into(),
        text: PUZZLE_TEXT.into(),
    }
    .render();
    w.add_issue(DATA, number, HASAMI, "OPEN", &format!("puzzle day-05 part-{part}"), &format!("Day 5, part {part}"), &body);
}

fn close_issue(w: &World, n: u64) {
    let d = w.issue_dir(DATA, n);
    let head = fs::read_to_string(d.join("head")).unwrap().replace("\"state\":\"OPEN\"", "\"state\":\"CLOSED\"");
    fs::write(d.join("head"), head).unwrap();
    fs::write(d.join("state"), "CLOSED").unwrap();
}

fn clone_of(w: &World) -> PathBuf {
    let d = w.root.join(format!("seedwork-{}", N.fetch_add(1, Ordering::SeqCst)));
    git(&w.root, &["clone", "-q", &w.data_bare().display().to_string(), &d.display().to_string()]);
    d
}

fn write_files(dir: &Path, files: &[(&str, &str)]) {
    for (p, text) in files {
        let path = dir.join(p);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }
}

/// Commits `files` on `main` of the data repo.
fn seed_main(w: &World, files: &[(&str, &str)]) {
    let d = clone_of(w);
    write_files(&d, files);
    git(&d, &["add", "-A"]);
    git(&d, &["commit", "-q", "-m", "seed main"]);
    git(&d, &["push", "-q", "origin", "HEAD:main"]);
}

/// Removes `paths` from `main`.
fn remove_from_main(w: &World, paths: &[&str]) {
    let d = clone_of(w);
    for p in paths {
        git(&d, &["rm", "-q", p]);
    }
    git(&d, &["commit", "-q", "-m", "remove"]);
    git(&d, &["push", "-q", "origin", "HEAD:main"]);
}

/// Pushes a branch of the data repo, from `main`, holding `files`.
fn seed_branch(w: &World, branch: &str, files: &[(&str, &str)]) {
    let d = clone_of(w);
    git(&d, &["checkout", "-q", "-b", branch, "origin/main"]);
    write_files(&d, files);
    git(&d, &["add", "-A"]);
    git(&d, &["commit", "-q", "-m", &format!("seed {branch}")]);
    git(&d, &["push", "-q", "origin", &format!("{branch}:refs/heads/{branch}")]);
}

fn merge_into_main(w: &World, branch: &str) {
    let d = clone_of(w);
    git(&d, &["merge", "-q", "--no-ff", "-m", "gate merge", &format!("origin/{branch}")]);
    git(&d, &["push", "-q", "origin", "HEAD:main"]);
}

fn crate_path(rig: &str) -> String {
    format!("2026/rigs/{rig}/day-05")
}

fn main_file(w: &World, path: &str) -> Option<String> {
    let out = Command::new("git")
        .current_dir(w.data_bare())
        .args(["show", &format!("refs/heads/main:{path}")])
        .output()
        .unwrap();
    out.status.success().then(|| String::from_utf8_lossy(&out.stdout).to_string())
}

fn branch_file(w: &World, branch: &str, path: &str) -> Option<String> {
    let out = Command::new("git")
        .current_dir(w.data_bare())
        .args(["show", &format!("refs/heads/{branch}:{path}")])
        .output()
        .unwrap();
    out.status.success().then(|| String::from_utf8_lossy(&out.stdout).to_string())
}

fn branch_tree(w: &World, branch: &str) -> Vec<String> {
    git(&w.data_bare(), &["ls-tree", "-r", "--name-only", &format!("refs/heads/{branch}")])
        .lines()
        .map(String::from)
        .collect()
}

/// The pushed branches of a rig for a part, on any issue.
fn solve_branches(w: &World, part: u8, rig: &str) -> Vec<String> {
    git(&w.data_bare(), &["for-each-ref", "--format=%(refname:short)", &format!("refs/heads/solve/day-05-part-{part}-{rig}-*")])
        .lines()
        .map(String::from)
        .collect()
}

fn the_branch(w: &World, part: u8, rig: &str) -> String {
    let b = solve_branches(w, part, rig);
    assert_eq!(b.len(), 1, "one part {part} branch of {rig} expected: {b:?}");
    b[0].clone()
}

fn is_ancestor(w: &World, ancestor: &str, of: &str) -> bool {
    Command::new("git")
        .current_dir(w.data_bare())
        .args(["merge-base", "--is-ancestor", ancestor, of])
        .status()
        .unwrap()
        .success()
}

fn on_main(w: &World, branch: &str) -> bool {
    is_ancestor(w, &format!("refs/heads/{branch}"), "refs/heads/main")
}

fn results_on(w: &World, issue: u64) -> Vec<ResultComment> {
    let d = w.issue_dir(DATA, issue);
    let n = fs::read_to_string(d.join("flat")).unwrap_or_default().lines().count();
    (1..=n)
        .filter_map(|i| {
            let a = fs::read_to_string(d.join(format!("author.{i}"))).ok()?;
            let b = fs::read_to_string(d.join(format!("raw.{i}"))).ok()?;
            ResultComment::parse(a.trim(), &b).ok()
        })
        .collect()
}

/// hasami accepts every result the controller commented on the issue.
fn accept_all(w: &mut World, issue: u64) {
    let rs = results_on(w, issue);
    assert!(!rs.is_empty(), "the controller commented no result on issue {issue}");
    for r in rs {
        let v = Verdict { commit: r.commit.clone(), answer: r.answer.clone(), result: "accepted".into(), wait_seconds: None };
        w.add_comment(DATA, issue, HASAMI, &v.render());
    }
}

fn extra(w: &World, rig: &str, script: &str) {
    fs::write(w.fake.join(format!("extra.key-{rig}")), script).unwrap();
}

fn rows_of(text: &str) -> Vec<serde_json::Value> {
    text.lines().filter(|l| !l.trim().is_empty()).map(|l| serde_json::from_str(l).expect("a row is JSON")).collect()
}

/// The solver row committed on `branch`.
fn committed_row(w: &World, branch: &str) -> serde_json::Value {
    for p in branch_tree(w, branch).iter().filter(|p| p.contains("records/") && p.ends_with(".jsonl")) {
        for r in rows_of(&branch_file(w, branch, p).unwrap()) {
            if r["role"] == "solver" {
                return r;
            }
        }
    }
    panic!("no solver row on {branch}")
}

fn controller_log(w: &World) -> String {
    fs::read_to_string(w.af.join("logs/controller.log")).unwrap_or_default()
}

// ---- 1. the explainer's files ----------------------------------------------------------------

// ---- helpers of B-48 -------------------------------------------------------------------------

const INIT: &str = "{\"type\":\"system\",\"subtype\":\"init\"}";
const FINAL: &str = "{\"type\":\"result\",\"subtype\":\"success\"}";

fn script_stream(w: &World, rig: &str, text: &str) {
    fs::write(w.fake.join(format!("stream.key-{rig}")), text).unwrap();
}

fn script_version(w: &World, harness: &str, out: &str, err: &str) {
    if !out.is_empty() {
        fs::write(w.fake.join(format!("version.{harness}.out")), out).unwrap();
    }
    if !err.is_empty() {
        fs::write(w.fake.join(format!("version.{harness}.err")), err).unwrap();
    }
}

/// `n` bytes of deterministic text that does not repeat quickly.
fn filler(n: usize) -> String {
    let mut x: u64 = 0x2545_f491_4f6c_dd1d;
    let mut s = String::with_capacity(n);
    for _ in 0..n {
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        s.push((b'a' + (x % 26) as u8) as char);
    }
    s
}

/// A recorded pi stream: its lines in order, and the lines that are not `message_update`.
struct PiStream {
    full: Vec<String>,
    kept: Vec<String>,
}

impl PiStream {
    fn text(&self) -> String {
        self.full.iter().map(|l| format!("{l}\n")).collect()
    }

    /// What the rig prints and the controller records: the fake's first and last events around it.
    fn recorded_kept(&self) -> Vec<String> {
        let mut v = vec![INIT.to_string()];
        v.extend(self.kept.iter().cloned());
        v.push(FINAL.to_string());
        v
    }
}

fn update(text: &str) -> String {
    format!(
        "{{\"type\":\"message_update\",\"assistantMessageEvent\":{{\"type\":\"text_delta\",\"delta\":\"x\"}},\"message\":{{\"role\":\"assistant\",\"content\":[{{\"type\":\"text\",\"text\":{}}}]}}}}",
        jstr(text)
    )
}

/// Updates of `update_bytes` bytes each, `updates` of them (spread through the message), and a
/// tool result of `tool_bytes` bytes of filler. Measures: 1 tool call, 1 test run, 100 input,
/// 10 cache read, 5 cache write and 50 output tokens.
fn pi_stream(updates: usize, update_bytes: usize, tool_bytes: usize) -> PiStream {
    let mut full = Vec::new();
    let mut kept = Vec::new();
    let mut add = |l: String, keep: bool| {
        full.push(l.clone());
        if keep {
            kept.push(l);
        }
    };
    add("{\"type\":\"agent_start\"}".into(), true);
    add("{\"type\":\"message_start\",\"message\":{\"role\":\"assistant\",\"content\":[]}}".into(), true);
    let pad = filler(update_bytes);
    for i in 0..updates / 2 {
        add(update(&format!("{}{i}", &pad)), false);
    }
    add("{\"type\":\"tool_execution_start\",\"toolCallId\":\"c1\",\"toolName\":\"bash\",\"args\":{\"command\":\"cargo test\"}}".into(), true);
    let output = format!("test result: ok. 1 passed; 0 failed; see message_update in the pi docs\n{}", filler(tool_bytes));
    add(
        format!(
            "{{\"type\":\"tool_execution_end\",\"toolCallId\":\"c1\",\"toolName\":\"bash\",\"isError\":false,\"result\":{{\"content\":[{{\"type\":\"text\",\"text\":{}}}]}}}}",
            jstr(&output)
        ),
        true,
    );
    for i in updates / 2..updates {
        add(update(&format!("{}{i}", &pad)), false);
    }
    add(
        "{\"type\":\"message_end\",\"message\":{\"role\":\"assistant\",\"content\":[{\"type\":\"text\",\"text\":\"final text\"}],\"usage\":{\"input\":100,\"output\":50,\"cacheRead\":10,\"cacheWrite\":5}}}".into(),
        true,
    );
    add("{\"type\":\"agent_end\"}".into(), true);
    PiStream { full, kept }
}

fn row_of(w: &World, rig: &str) -> serde_json::Value {
    committed_row(w, &the_branch(w, 1, rig))
}

fn pushed_runs(w: &World, rig: &str) -> Vec<String> {
    let b = the_branch(w, 1, rig);
    branch_tree(w, &b).into_iter().filter(|p| p.starts_with("2026/runs/") && p.contains(&format!("-{rig}-r"))).collect()
}

fn pushed_bytes(w: &World, rig: &str, name: &str) -> Option<Vec<u8>> {
    let b = the_branch(w, 1, rig);
    let path = pushed_runs(w, rig).into_iter().find(|p| p.ends_with(&format!("/{name}")))?;
    let out = Command::new("git")
        .current_dir(w.data_bare())
        .args(["show", &format!("refs/heads/{b}:{path}")])
        .output()
        .unwrap();
    assert!(out.status.success());
    Some(out.stdout)
}

/// The stream the controller recorded in the rig's run directory, before any push.
fn recorded_stream(w: &World, rig: &str) -> Vec<u8> {
    fn walk(d: &Path, rig: &str, out: &mut Vec<PathBuf>) {
        for e in fs::read_dir(d).into_iter().flatten().flatten() {
            let p = e.path();
            if p.is_dir() {
                walk(&p, rig, out);
            } else if p.file_name().is_some_and(|n| n == "stream.jsonl") && p.parent().and_then(|q| q.file_name()).is_some_and(|n| n == rig) {
                out.push(p);
            }
        }
    }
    let mut found = Vec::new();
    walk(&w.af.join("records"), rig, &mut found);
    assert_eq!(found.len(), 1, "one recorded stream of {rig} expected: {found:?}");
    fs::read(&found[0]).unwrap()
}

fn gunzip(bytes: &[u8]) -> Vec<u8> {
    use std::io::Write;
    let mut child = Command::new("gzip")
        .args(["-dc"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .expect("gzip runs");
    let mut stdin = child.stdin.take().unwrap();
    let data = bytes.to_vec();
    let writer = std::thread::spawn(move || {
        let _ = stdin.write_all(&data);
    });
    let out = child.wait_with_output().unwrap();
    writer.join().unwrap();
    assert!(out.status.success(), "the pushed .gz is a gzip file");
    out.stdout
}

fn lines(bytes: &[u8]) -> Vec<String> {
    String::from_utf8(bytes.to_vec()).expect("a stream is UTF-8").lines().map(String::from).collect()
}

/// Compares two streams line by line and reports the first difference, cut short.
fn same_lines(got: &[String], want: &[String], what: &str) {
    let cut = |l: Option<&String>| l.map_or("<no line>".to_string(), |l| l.chars().take(160).collect::<String>());
    for i in 0..got.len().max(want.len()) {
        assert!(got.get(i) == want.get(i), "{what}: line {i} differs ({} lines pushed, {} expected)\n  pushed:   {}\n  expected: {}", got.len(), want.len(), cut(got.get(i)), cut(want.get(i)));
    }
}

fn world_with(name: &str, setup: impl FnOnce(&World)) -> World {
    let mut w = World::new(name);
    setup(&w);
    part_issue(&mut w, 12, 1);
    w.run_ok(&[]);
    w
}

// ---- 1. the harness version ------------------------------------------------------------------


const OMP: &str = include_str!("fixtures/omp-two-tools.jsonl");

/// The recorded stream's lines that are not `message_update` events, between the fake's own
/// first and last events.
fn omp_kept() -> Vec<String> {
    let mut v = vec![INIT.to_string()];
    v.extend(OMP.lines().filter(|l| !l.contains("\"type\":\"message_update\"")).map(String::from));
    v.push(FINAL.to_string());
    v
}

#[test]
fn an_omp_row_names_the_version_omp_prints() {
    let w = world_with("omp-version", |w| {
        script_stream(w, "rig-om", OMP);
        script_version(w, "omp", "omp/19.1.1\n", "");
        script_version(w, "pi", "", "0.73.1\n");
    });
    assert!(w.log("version.log").lines().any(|l| l == "VERSION omp"), "omp --version was run:\n{}", w.log("version.log"));
    assert_eq!(row_of(&w, "rig-om")["harness_version"], "19.1.1", "{}", controller_log(&w));
    assert_eq!(row_of(&w, "rig-pi")["harness_version"], "0.73.1");
}

#[test]
fn the_row_of_an_omp_run_holds_its_tokens_tool_calls_and_model_time() {
    let w = world_with("omp-row", |w| script_stream(w, "rig-om", OMP));
    let row = row_of(&w, "rig-om");
    assert_eq!(row["harness"], "omp");
    assert_eq!(row["model"], "qwen3.6-35b-a3b-mtp");
    assert_eq!(row["provider"], "llama");
    assert_eq!(row["tokens_input"], 4936, "{}", controller_log(&w));
    assert_eq!(row["tokens_cached"], 9683);
    assert_eq!(row["tokens_output"], 120);
    assert_eq!(row["tool_calls"], 2);
    let secs = row["model_seconds"].as_f64().expect("omp reports its model time");
    assert!((secs - 20.002608086).abs() < 1e-6, "{secs}");
}

#[test]
fn a_pushed_omp_stream_leaves_out_message_update_events_and_keeps_every_other_event_in_order() {
    let w = world_with("omp-thin", |w| script_stream(w, "rig-om", OMP));
    let pushed = pushed_bytes(&w, "rig-om", "stream.jsonl").expect("the omp stream is pushed as stream.jsonl");
    let got = lines(&pushed);
    assert!(!got.iter().any(|l| l.contains("\"type\":\"message_update\"")), "no message_update event is pushed");
    same_lines(&got, &omp_kept(), "every event but message_update, byte for byte, in the recorded order");
    let full = lines(&recorded_stream(&w, "rig-om"));
    assert_eq!(full.iter().filter(|l| l.contains("\"type\":\"message_update\"")).count(), 74, "the controller keeps the full stream");
}
