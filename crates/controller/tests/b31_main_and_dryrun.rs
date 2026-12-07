//! Acceptance tests for B-31 (docs/plan.md#controller and #dry-run): once the gate has accepted a
//! part and every seat's run on it has ended, the controller opens and merges a PR of each rig's
//! last branch for the part that is not on `main` yet, so `main` holds every rig's crate side by
//! side; every finished rig's crate is pushed, a failing one included; a dry-run part's crates
//! live under `dryrun/YYYY/rigs/<rig>/day-NN`; a part 1 workspace starts empty; a part 2
//! workspace starts from the rig's own last part 1 branch, merged or not. Standard library,
//! `factory-core` and `controller`'s own `solve_branch`, with the fakes of B-17 and B-29: the real
//! `controller` binary runs passes against a fake `gh` and `docker` on its PATH and real `git`
//! over local bare repositories.
//!
//! The spec names no interfaces, so these tests fix what the fakes need, following what the
//! gate already does (`aoc-gate`'s `gh pr create` and `gh pr merge`):
//!
//! * The controller opens a PR with `gh pr create --repo scottrfrancis/agent-factory-data
//!   --base main --head BRANCH ...` and merges it with `gh pr merge TARGET --repo ...`, where
//!   TARGET is the URL `gh pr create` printed. The fake merges the PR's branch into the bare
//!   data repo's `main`. It also answers `gh pr list --head BRANCH --json ...` from the PRs
//!   opened so far. Merging a branch with plain `git` is not what is tested, so the tests look
//!   only at `main` and at the PRs the fake saw (`pr.map`, one `NUMBER HEAD` line per PR).
//! * A branch is "the gate accepted the part" when hasami's `accepted` verdict names a result
//!   on the part's issue, open or closed.
//! * Branches are found by what they hold: a rig's crate is the tree under its crate path.
//!   Part 1 branches that the tests seed are named as `controller::solve_branch` names them.
//! * A rig's container finds its workspace at `/work`; the fake keeps a copy of what it found
//!   in `ws.<key>/`.
//!
//! The puzzle: "double the number". Examples 3 -> 6 and 10 -> 20, real input 21 -> 42.

#![allow(dead_code)]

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
        let rigs_toml = THREE_RIGS.to_string();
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
const THREE_RIGS: &str = "{
  rigs = {
    rig-a = { harness = \"claude-code\", model = \"claude-opus-5-5\", provider = \"anthropic\" },
    rig-b = { harness = \"pi\", model = \"claude-opus-5-5\", provider = \"anthropic\" },
    rig-c = { harness = \"pi\", model = \"coder\", provider = \"litellm\" },
  },
}
";

fn rig_names() -> Vec<String> {
    RigConfig::parse(THREE_RIGS).unwrap().rigs.into_iter().map(|r| r.name).collect()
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
/// Right on the examples, 43 on the real input.
const DOUBLE_PLUS_ONE_ON_REAL: &str = "read n < input.txt; if [ \"$n\" = 21 ]; then echo 43; else echo $((n * 2)); fi";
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

/// The lines the result comments name, `rigs:` or `rig:`, sorted.
fn commented_rigs(w: &World) -> Vec<String> {
    let mut v: Vec<String> = w.new_agreed().iter().flat_map(|a| a.lines()).collect();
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

// ---- helpers --------------------------------------------------------------------------------
const WRONG: &str = "echo 7";
/// Right on the examples, 41 on the real input.
const TOO_LOW_ON_REAL: &str = "read n < input.txt; if [ \"$n\" = 21 ]; then echo 41; else echo $((n * 2)); fi";

fn marker(w: &World, rig: &str, text: &str) {
    fs::write(w.fake.join(format!("marker.key-{rig}")), text).unwrap();
}

fn live_issue(w: &mut World) {
    w.puzzle_issue();
}

fn dry_issue(w: &mut World, part: u8, number: u64) {
    let body = PuzzleIssue {
        day: 5,
        part,
        input: "dryrun/2023/day-05/input.txt".into(),
        url: "https://adventofcode.com/2023/day/5".into(),
        text: PUZZLE_TEXT.into(),
    }
    .render_dry_run();
    w.add_issue(DATA, number, HASAMI, "OPEN", "puzzle", &format!("Dry run 2023, day 5, part {part}"), &body);
}

fn part2_issue(w: &mut World, number: u64) {
    let body = PuzzleIssue {
        day: 5,
        part: 2,
        input: "2026/day-05/input.txt".into(),
        url: "https://adventofcode.com/2026/day/5".into(),
        text: PUZZLE_TEXT.into(),
    }
    .render();
    w.add_issue(DATA, number, HASAMI, "OPEN", "puzzle", "Day 5, part 2", &body);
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

/// Pushes a branch of the data repo, from `main`, holding `files`.
fn seed_branch(w: &World, branch: &str, files: &[(&str, &str)]) {
    let d = clone_of(w);
    git(&d, &["checkout", "-q", "-b", branch, "origin/main"]);
    write_files(&d, files);
    git(&d, &["add", "-A"]);
    git(&d, &["commit", "-q", "-m", &format!("seed {branch}")]);
    git(&d, &["push", "-q", "origin", &format!("{branch}:refs/heads/{branch}")]);
}

/// Merges a branch into `main` as the gate's PR would.
fn merge_into_main(w: &World, branch: &str) {
    let d = clone_of(w);
    git(&d, &["merge", "-q", "--no-ff", "-m", "gate merge", &format!("origin/{branch}")]);
    git(&d, &["push", "-q", "origin", "HEAD:main"]);
}

fn main_hash(w: &World) -> String {
    git(&w.data_bare(), &["rev-parse", "refs/heads/main"])
}

fn main_tree(w: &World) -> Vec<String> {
    git(&w.data_bare(), &["ls-tree", "-r", "--name-only", "refs/heads/main"]).lines().map(String::from).collect()
}

fn main_file(w: &World, path: &str) -> String {
    git(&w.data_bare(), &["show", &format!("refs/heads/main:{path}")])
}

/// The crate path of a rig's day 5: `2026/rigs/<rig>/day-05`, or the dry run's.
fn crate_path(root: &str, rig: &str) -> String {
    format!("{root}/rigs/{rig}/day-05")
}

/// Every branch other than `main` whose tree holds a file under `prefix`.
fn branches_holding(w: &World, prefix: &str) -> Vec<String> {
    let bare = w.data_bare();
    git(&bare, &["for-each-ref", "--format=%(refname:short)", "refs/heads"])
        .lines()
        .filter(|b| *b != "main")
        .filter(|b| {
            git(&bare, &["ls-tree", "-r", "--name-only", &format!("refs/heads/{b}")])
                .lines()
                .any(|p| p.starts_with(prefix))
        })
        .map(String::from)
        .collect()
}

fn branch_tree(w: &World, branch: &str) -> Vec<String> {
    git(&w.data_bare(), &["ls-tree", "-r", "--name-only", &format!("refs/heads/{branch}")])
        .lines()
        .map(String::from)
        .collect()
}

fn pr_heads(w: &World) -> Vec<String> {
    w.log("pr.map").lines().filter_map(|l| l.split_whitespace().nth(1)).map(String::from).collect()
}

fn merged_prs(w: &World) -> usize {
    w.log("pr.merged").lines().count()
}

fn accept(w: &mut World, r: &ResultComment) {
    let v = Verdict { commit: r.commit.clone(), answer: r.answer.clone(), result: "accepted".into(), wait_seconds: None };
    w.add_comment(DATA, 12, HASAMI, &v.render());
}

fn reject(w: &mut World, r: &ResultComment, word: &str) {
    let v = Verdict { commit: r.commit.clone(), answer: r.answer.clone(), result: word.into(), wait_seconds: None };
    w.add_comment(DATA, 12, HASAMI, &v.render());
}

/// The result comment that names `rig` among its lines. B-66: an agreed answer is one comment,
/// whose `rig:` is whichever line printed first, so a test finds it by any line it names.
fn result_of(w: &World, rig: &str) -> ResultComment {
    w.new_agreed()
        .into_iter()
        .find(|a| a.lines().iter().any(|l| l == rig))
        .map(|a| a.result)
        .unwrap_or_else(|| panic!("no result comment names {rig}"))
}

/// The result comment for `answer`.
fn result_for(w: &World, answer: &str) -> ResultComment {
    w.new_results()
        .into_iter()
        .find(|r| r.answer.as_deref() == Some(answer))
        .unwrap_or_else(|| panic!("no result comment for {answer}"))
}

fn close_issue(w: &World, n: u64) {
    let d = w.issue_dir(DATA, n);
    let head = fs::read_to_string(d.join("head")).unwrap().replace("\"state\":\"OPEN\"", "\"state\":\"CLOSED\"");
    fs::write(d.join("head"), head).unwrap();
    fs::write(d.join("state"), "CLOSED").unwrap();
}

fn found(w: &World, rig: &str, path: &str) -> Option<String> {
    fs::read_to_string(w.fake.join(format!("ws.key-{rig}")).join(path)).ok()
}

fn rig_dirs_found(w: &World, rig: &str) -> Vec<String> {
    let root = w.fake.join(format!("ws.key-{rig}"));
    let mut out = Vec::new();
    let mut stack = vec![root.clone()];
    while let Some(d) = stack.pop() {
        for e in fs::read_dir(&d).into_iter().flatten().flatten() {
            let p = e.path();
            if p.is_dir() {
                stack.push(p);
            } else {
                out.push(p.strip_prefix(&root).unwrap().display().to_string());
            }
        }
    }
    out.sort();
    out
}

fn assert_crate_on_main(w: &World, root: &str, rigs: &[&str]) {
    let tree = main_tree(w);
    for rig in rigs {
        let want = format!("{}/day05/src/main.rs", crate_path(root, rig));
        assert!(tree.contains(&want), "main lacks {want}:\n{}", tree.join("\n"));
    }
}

// ---- every finished rig's crate is pushed ------------------------------------------------------

#[test]
fn every_finished_rigs_crate_and_record_are_pushed_to_a_branch_a_failing_one_included() {
    let mut w = World::new("push-all");
    live_issue(&mut w);
    // B-59: rig-b prints the right answer too, so two lines agree and the gate gets it.
    behave(&w, "rig-c", CRASH_ON_REAL);
    w.run_ok(&[]);

    let rigs = rig_names();
    assert_eq!(rigs.len(), 3, "the tests assume the three rigs of config/rigs.toml");
    // B-66: the answer two lines print is one comment naming both; which printed first varies.
    assert_eq!(w.new_results().len(), 1, "one comment for the agreed answer");
    assert_eq!(
        commented_rigs(&w),
        vec!["rig-a".to_string(), "rig-b".to_string()],
        "only the answer two lines print reaches the gate, and the comment names both"
    );
    for rig in &rigs {
        let prefix = format!("{}/", crate_path("2026", rig));
        let branches = branches_holding(&w, &prefix);
        assert_eq!(branches.len(), 1, "{rig} has one branch holding its crate, got {branches:?}");
        let tree = branch_tree(&w, &branches[0]);
        assert!(tree.iter().any(|p| p.ends_with("day05/src/main.rs") && p.starts_with(&prefix)), "{rig}: {tree:?}");
        assert!(tree.iter().any(|p| p.starts_with("2026/records/")), "{rig}'s record is on its branch: {tree:?}");
    }
}

#[test]
fn nothing_reaches_main_and_no_pr_opens_before_the_part_is_accepted() {
    let mut w = World::new("not-yet");
    live_issue(&mut w);
    // B-59: rig-b prints the right answer too, so two lines agree and the gate gets it.
    behave(&w, "rig-c", CRASH_ON_REAL);
    let before = main_hash(&w);
    w.run_ok(&[]);
    for rig in rig_names() {
        let held = branches_holding(&w, &format!("{}/", crate_path("2026", &rig)));
        assert_eq!(held.len(), 1, "{rig}'s crate waits on its branch: {held:?}");
    }
    // A result awaits its verdict; a second pass still merges nothing.
    w.run_ok(&[]);
    assert_eq!(main_hash(&w), before, "main moved before the gate accepted the part");
    assert!(pr_heads(&w).is_empty(), "a PR opened before the part was accepted: {:?}", pr_heads(&w));
    assert_eq!(merged_prs(&w), 0);
}

// ---- once accepted, every rig's crate reaches main -----------------------------------------

#[test]
fn an_accepted_part_puts_every_rigs_crate_on_main_the_crashing_one_too() {
    let mut w = World::new("accepted");
    live_issue(&mut w);
    // B-59: rig-b prints the right answer too, so two lines agree and the gate gets it.
    behave(&w, "rig-c", CRASH_ON_REAL);
    w.run_ok(&[]);
    let a = result_of(&w, "rig-a");
    let rigs = rig_names();
    let branches: Vec<String> =
        rigs.iter().flat_map(|r| branches_holding(&w, &format!("{}/", crate_path("2026", r)))).collect();
    accept(&mut w, &a);
    let starts = rig_starts(&w).len();

    w.run_ok(&[]);

    let refs: Vec<&str> = rigs.iter().map(String::as_str).collect();
    assert_crate_on_main(&w, "2026", &refs);
    let mut heads = pr_heads(&w);
    heads.sort();
    let mut want = branches.clone();
    want.sort();
    assert_eq!(heads, want, "one PR for each rig's branch");
    assert_eq!(merged_prs(&w), 3, "each PR is merged");
    assert_eq!(rig_starts(&w).len(), starts, "an accepted part starts no run");
    let cmd = w.log("pr.log");
    assert!(cmd.contains("--base main"), "{cmd}");
    assert!(!w.log("gh-unknown.log").contains("pr merge --admin"), "no bypass of review");
}

#[test]
fn a_rig_the_gate_already_merged_gets_no_second_pr_and_the_others_still_merge() {
    let mut w = World::new("gate-merged");
    live_issue(&mut w);
    // B-59: rig-b prints the right answer too, so two lines agree and the gate gets it.
    behave(&w, "rig-c", CRASH_ON_REAL);
    w.run_ok(&[]);
    let a = result_of(&w, "rig-a");
    accept(&mut w, &a);
    merge_into_main(&w, &a.branch);

    w.run_ok(&[]);

    assert_crate_on_main(&w, "2026", &["rig-a", "rig-b", "rig-c"]);
    let heads = pr_heads(&w);
    assert!(!heads.contains(&a.branch), "rig-a's branch is on main already: {heads:?}");
    assert_eq!(heads.len(), 2, "{heads:?}");
}

#[test]
fn a_closed_issue_whose_part_was_accepted_still_gets_its_crates_merged_and_starts_no_run() {
    let mut w = World::new("closed-accepted");
    live_issue(&mut w);
    // B-59: rig-b prints the right answer too, so two lines agree and the gate gets it.
    behave(&w, "rig-c", CRASH_ON_REAL);
    w.run_ok(&[]);
    let a = result_of(&w, "rig-a");
    accept(&mut w, &a);
    // The gate closes the issue after it accepts.
    close_issue(&w, 12);
    let starts = rig_starts(&w).len();

    w.run_ok(&[]);

    assert_crate_on_main(&w, "2026", &["rig-a", "rig-b", "rig-c"]);
    assert_eq!(rig_starts(&w).len(), starts, "a closed issue starts no run");
}

#[test]
fn a_second_pass_after_the_merge_opens_no_more_prs() {
    let mut w = World::new("idempotent");
    live_issue(&mut w);
    // B-59: rig-b prints the right answer too, so two lines agree and the gate gets it.
    behave(&w, "rig-c", CRASH_ON_REAL);
    w.run_ok(&[]);
    let a = result_of(&w, "rig-a");
    accept(&mut w, &a);
    w.run_ok(&[]);
    let (prs, hash) = (pr_heads(&w).len(), main_hash(&w));
    assert_eq!(prs, 3);

    w.run_ok(&[]);
    w.run_ok(&[]);
    assert_eq!(pr_heads(&w).len(), prs, "no PR is opened twice");
    assert_eq!(main_hash(&w), hash);
}

#[test]
fn no_rig_is_merged_while_a_seat_still_runs() {
    let mut w = World::new("seat-running");
    live_issue(&mut w);
    // rig-a was accepted earlier, with its branch pushed. rig-b and rig-c start now, and rig-b
    // is still running when rig-c has ended.
    let branch = controller::solve_branch(5, 1, "rig-a", 12, 1);
    seed_branch(
        &w,
        &branch,
        &[
            ("2026/rigs/rig-a/day-05/Cargo.toml", "[workspace]\nmembers = [\"day05\"]\n"),
            ("2026/rigs/rig-a/day-05/day05/src/main.rs", "fn main() {}\n"),
            ("2026/records/seed.jsonl", "{}\n"),
        ],
    );
    let tip = git(&w.data_bare(), &["rev-parse", &format!("refs/heads/{branch}")]);
    let r = ResultComment {
        kind: "puzzle".into(),
        part: Some(1),
        rig: "rig-a".into(),
        branch: branch.clone(),
        base: main_hash(&w),
        commit: tip,
        answer: Some("42".into()),
        tests: None,
    };
    w.add_comment(DATA, 12, SCOTT_ACCOUNT, &r.render());
    accept(&mut w, &r);
    fs::write(w.fake.join("slow.key-rig-b"), "").unwrap();

    w.run_ok(&[]);

    assert_eq!(w.log("during.key-rig-b").trim(), "0", "a PR was merged while rig-b still ran");
    assert!(rig_starts(&w).contains(&"key-rig-b".to_string()), "rig-b ran");
    assert_crate_on_main(&w, "2026", &["rig-a", "rig-b", "rig-c"]);
}

#[test]
fn a_rigs_last_branch_is_merged_after_a_rerun_and_not_an_earlier_one() {
    let mut w = World::new("rerun-last");
    live_issue(&mut w);
    // B-59: an answer is commented only when two lines print it, so rig-a, rig-b and rig-c all
    // print 42 on the first run. B-66: that is one comment, and its rejection holds the part and
    // starts every line again, so the second round prints 43 on the real input (the examples
    // still pass) and the gate's verdict on it is the test's own.
    marker(&w, "rig-b", "run1\n");
    w.run_ok(&[]);
    let b = result_of(&w, "rig-b");
    assert_eq!(b.answer.as_deref(), Some("42"));
    let first_branch = controller::solve_branch(5, 1, "rig-b", 12, 1);

    // The gate calls 42 too low. Every line reruns, rig-b included, and 43 is commented.
    reject(&mut w, &b, "too-low");
    for rig in rig_names() {
        behave(&w, &rig, DOUBLE_PLUS_ONE_ON_REAL);
    }
    marker(&w, "rig-b", "run2\n");
    w.run_ok(&[]);
    w.run_ok(&[]);
    let a = result_for(&w, "43");
    accept(&mut w, &a);
    w.run_ok(&[]);
    w.run_ok(&[]);

    assert!(
        rig_starts(&w).iter().filter(|k| *k == "key-rig-b").count() >= 2,
        "rig-b reran after the rejection"
    );
    assert_eq!(
        main_file(&w, "2026/rigs/rig-b/day-05/day05/src/marker.rs").trim(),
        "run2",
        "main holds rig-b's last run"
    );
    let heads = pr_heads(&w);
    assert!(!heads.contains(&first_branch), "the earlier run's branch {first_branch} was merged: {heads:?}");
    assert_crate_on_main(&w, "2026", &["rig-a", "rig-b", "rig-c"]);
}

// ---- dry runs ------------------------------------------------------------------------------

#[test]
fn a_dry_run_parts_crates_are_pushed_under_dryrun_and_never_under_2026_rigs() {
    let mut w = World::new("dry-push");
    seed_main(&w, &[("dryrun/2023/day-05/input.txt", "21\n")]);
    dry_issue(&mut w, 1, 12);
    // B-59: rig-b prints the right answer too, so two lines agree and the gate gets it.
    behave(&w, "rig-c", CRASH_ON_REAL);
    w.run_ok(&[]);

    for rig in rig_names() {
        let prefix = format!("{}/", crate_path("dryrun/2023", &rig));
        let branches = branches_holding(&w, &prefix);
        assert_eq!(branches.len(), 1, "{rig}'s dry-run crate is pushed, got {branches:?}");
    }
    let live = branches_holding(&w, "2026/rigs/");
    assert!(live.is_empty(), "a dry run wrote under 2026/rigs on {live:?}");
}

#[test]
fn an_accepted_dry_run_part_puts_every_crate_on_main_under_dryrun_only() {
    let mut w = World::new("dry-merge");
    seed_main(&w, &[("dryrun/2023/day-05/input.txt", "21\n")]);
    dry_issue(&mut w, 1, 12);
    // B-59: rig-b prints the right answer too, so two lines agree and the gate gets it.
    behave(&w, "rig-c", CRASH_ON_REAL);
    w.run_ok(&[]);
    let a = result_of(&w, "rig-a");
    accept(&mut w, &a);

    w.run_ok(&[]);

    assert_crate_on_main(&w, "dryrun/2023", &["rig-a", "rig-b", "rig-c"]);
    let live: Vec<String> = main_tree(&w).into_iter().filter(|p| p.starts_with("2026/rigs/")).collect();
    assert!(live.is_empty(), "dry-run code mixed with the event's: {live:?}");
}

// ---- workspaces ----------------------------------------------------------------------------

#[test]
fn a_part_1_workspace_starts_empty_though_main_holds_a_crate_at_the_rigs_path() {
    let mut w = World::new("part1-empty");
    let mut files = Vec::new();
    let texts: Vec<(String, &str)> = rig_names()
        .iter()
        .flat_map(|r| {
            let base = crate_path("2026", r);
            [
                (format!("{base}/Cargo.toml"), "[workspace]\nmembers = [\"day05\"]\n"),
                (format!("{base}/day05/src/stale.rs"), "// from an earlier try\n"),
            ]
        })
        .collect();
    for (p, t) in &texts {
        files.push((p.as_str(), *t));
    }
    seed_main(&w, &files);
    live_issue(&mut w);
    w.run_ok(&[]);

    for rig in rig_names() {
        assert!(rig_starts(&w).contains(&format!("key-{rig}")));
        let seen: Vec<String> = rig_dirs_found(&w, &rig)
            .into_iter()
            .filter(|p| p != "CLAUDE.md" && p != "AGENTS.md")
            .collect();
        assert!(seen.is_empty(), "{rig}'s part 1 workspace is not empty: {seen:?}");
    }
}

fn part1_files(root: &str, rig: &str, day: &str, text: &str) -> Vec<(String, String)> {
    vec![
        (format!("{root}/rigs/{rig}/day-{day}/Cargo.toml"), "[workspace]\nmembers = [\"day05\"]\n".into()),
        (format!("{root}/rigs/{rig}/day-{day}/day05/src/part1.rs"), text.into()),
    ]
}

fn seed_part1(w: &World, root: &str, rig: &str, day: &str, branch: &str, text: &str) {
    let files = part1_files(root, rig, day, text);
    let refs: Vec<(&str, &str)> = files.iter().map(|(a, b)| (a.as_str(), b.as_str())).collect();
    seed_branch(w, branch, &refs);
}

#[test]
fn a_part_2_workspace_starts_from_the_rigs_own_last_part_1_branch_though_it_is_not_on_main() {
    let mut w = World::new("part2-own");
    for rig in rig_names() {
        seed_part1(&w, "2026", &rig, "05", &controller::solve_branch(5, 1, &rig, 12, 1), &format!("// {rig} first\n"));
    }
    // rig-b's last run on part 1 is its second.
    seed_part1(&w, "2026", "rig-b", "05", &controller::solve_branch(5, 1, "rig-b", 12, 2), "// rig-b second\n");
    // Decoys: an earlier day's crate, and a dry run's crate, each on a branch with higher numbers.
    seed_part1(&w, "2026", "rig-a", "04", &controller::solve_branch(4, 1, "rig-a", 20, 1), "// day 4\n");
    seed_part1(&w, "dryrun/2023", "rig-a", "05", &controller::solve_branch(5, 1, "rig-a", 30, 1), "// dry run\n");
    part2_issue(&mut w, 13);
    w.run_ok(&[]);

    for (rig, want) in [("rig-a", "// rig-a first"), ("rig-b", "// rig-b second"), ("rig-c", "// rig-c first")] {
        let got = found(&w, rig, "day05/src/part1.rs")
            .unwrap_or_else(|| panic!("{rig}'s part 2 workspace lacks its part 1 code: {:?}", rig_dirs_found(&w, rig)));
        assert_eq!(got.trim(), want, "{rig}");
        assert!(found(&w, rig, "Cargo.toml").is_some(), "{rig}: the workspace manifest comes along");
    }
}

#[test]
fn a_dry_run_part_2_starts_from_the_rigs_own_dry_run_part_1_branch_not_a_live_or_another_years_crate() {
    let mut w = World::new("part2-dry");
    seed_main(
        &w,
        &[
            ("dryrun/2023/day-05/input.txt", "21\n"),
            ("2026/rigs/rig-a/day-05/day05/src/part1.rs", "// live on main\n"),
            ("2026/rigs/rig-a/day-05/Cargo.toml", "[workspace]\nmembers = [\"day05\"]\n"),
        ],
    );
    seed_part1(&w, "dryrun/2023", "rig-a", "05", &controller::solve_branch(5, 1, "rig-a", 12, 1), "// dry 2023\n");
    seed_part1(&w, "2026", "rig-a", "05", &controller::solve_branch(5, 1, "rig-a", 20, 1), "// live branch\n");
    seed_part1(&w, "dryrun/2022", "rig-a", "05", &controller::solve_branch(5, 1, "rig-a", 15, 1), "// dry 2022\n");
    dry_issue(&mut w, 2, 13);
    w.run_ok(&[]);

    let got = found(&w, "rig-a", "day05/src/part1.rs")
        .unwrap_or_else(|| panic!("rig-a's workspace lacks its part 1 code: {:?}", rig_dirs_found(&w, "rig-a")));
    assert_eq!(got.trim(), "// dry 2023");
}
