//! Acceptance tests for B-79, pass side (docs/plan.md#lines-with-several-positions): an omp seat
//! on dev, started by the real `controller` binary in a puzzle pass against B-54's fake `gh`, a
//! fake `docker` and real `git`, as in `b54_omp_pass.rs`. The seat is line B's plan position as a
//! one-position line, omp on `claude-opus-5-5` through the proxy, beside a pi seat on the same
//! model. The recorded omp stream is `tests/fixtures/omp-two-tools.jsonl`, with made-up tasks.
//! The puzzle: "double the number".
//!
//! The fake `docker` is B-54's with three changes: the version read logs the image it ran in, a
//! rig container is told by an environment value that is one of the env file's keys (`key-*`)
//! whatever the variable's name, and a rig container's argv and a copy of each of its mounts'
//! sources, as they are when the container starts, are kept in `seat.<key>/`.
//!
//! Contracts fixed by these tests:
//!
//! * An omp seat on dev runs in the image `af-puzzle:omp` (`images/puzzle-omp`, which B-55
//!   builds on dev), and a seat of another harness in the puzzle image
//!   (the harness's entry in `[images]` of `config/classes.toml`, `af-puzzle:stage0` here).
//! * The pass reads omp's version with `omp --version` in `af-puzzle:omp`, and pi's in the
//!   puzzle image.
//! * The seat's container finds `agent/models.yml` in its writable `/home/rig/.omp`, declaring
//!   one OpenAI-compatible provider at the proxy (`http://litellm:4000` or that with `/v1`) that
//!   serves the seat's model and takes its key from a variable that the container's environment
//!   sets to the line's key from dev's env file, `LITELLM_KEY_<RIG>`. `--model` names that
//!   provider and the model.
//! * The container gets that key once, no other line's key, and nothing of the controller's own
//!   environment.
//! * The seat's row holds the stream's tokens by type, its tool calls and omp's version.
#![allow(dead_code)]

mod b79_common;

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::OnceLock;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use b79_common::*;
use factory_core::{PuzzleIssue, ResultComment, RigConfig};

const HASAMI: &str = "hasami-scootersoft";
const DATA: &str = "agent-factory-data";
const FACTORY: &str = "agent-factory";
const PUZZLE_TEXT: &str = "Double the number you are given.\n";
const OMP: &str = include_str!("fixtures/omp-two-tools.jsonl");
const OMP_IMAGE: &str = "af-puzzle:omp";
const PUZZLE_IMAGE: &str = "af-puzzle:stage0";
const PROXY: &str = "http://litellm:4000";
const OMP_KEY: &str = "key-rig-om";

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
__KEEP_MOUNTS__
echo "$*" >> $F/docker.log
cmd=$1; shift
case "$cmd" in
  kill|stop|rm) echo "$cmd $*" >> $F/docker-stop.log; exit 0;;
  run) ;;
  *) exit 0;;
esac
# `docker run ... IMAGE HARNESS --version`: the pass's version read, logged with its image.
last=; before=; image=
for a in "$@"; do image=$before; before=$last; last=$a; done
if [ "$last" = "--version" ]; then
  echo "VERSION $image $before" >> $F/version.log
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
    *=key-*) key=${a#*=};;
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

# A rig container: the validator or a solver, by its proxy key. Its argv and its mounts as the
# container finds them are kept in seat.KEY.
[ -n "$key" ] && [ -n "$ws" ] || exit 4
rm -rf "$F/seat.$key"; mkdir -p "$F/seat.$key"
printf '%s\0' "$@" > "$F/seat.$key/argv"
keep_mounts "$F/seat.$key" "$@"
mkdir -p $F/prompts
cat > $F/prompts/$key.$$
case "$key" in key-validator) role=validator;; *) role=solver;; esac
echo "RIG $key $role" >> $F/rigs.log
if ! grep -q "Double the number" "$pz/puzzle.md" 2>/dev/null; then echo "NOPUZZLE $key" >> $F/rigs.log; exit 3; fi
printf '%s\n' '{"type":"system","subtype":"init"}'
if [ -f "$F/stream.$key" ]; then
  cat "$F/stream.$key"
else
  printf '%s\n' '{"type":"assistant","message":{"id":"m1","content":[{"type":"tool_use","id":"t1","name":"Bash","input":{"command":"cargo test"}}],"usage":{"input_tokens":5,"output_tokens":5}}}'
fi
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
  echo 'read n < input.txt; echo $((n * 2))' >> "$sol"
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
        let root = std::env::temp_dir().join(format!("b79p-{}-{}-{name}", std::process::id(), N.fetch_add(1, Ordering::SeqCst)));
        let _ = fs::remove_dir_all(&root);
        let (fake, home, af, remotes) =
            (root.join("fake"), root.join("home"), root.join("af"), root.join("remotes"));
        for d in [&fake, &home, &af, &remotes, &fake.join("bin"), &fake.join("gh"), &home.join(".config/agent-factory"), &af.join("config")] {
            fs::create_dir_all(d).unwrap();
        }
        script(&fake.join("bin/gh"), FAKE_GH, &fake, &remotes);
        script(&fake.join("bin/docker"), &FAKE_DOCKER.replace("__KEEP_MOUNTS__", KEEP_MOUNTS), &fake, &remotes);

        // The two repositories GitHub would hold.
        let rigs_toml = RIGS.to_string();
        fs::write(af.join("config/rigs.toml"), &rigs_toml).unwrap();
        fs::write(af.join("config/classes.toml"), CLASSES).unwrap();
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

/// The image each harness runs in: omp's own, the puzzle image for the others.
const CLASSES: &str = "[images]
claude-code = \"af-puzzle:stage0\"
pi = \"af-puzzle:stage0\"
codex = \"af-puzzle:stage0\"
omp = \"af-puzzle:omp\"

[classes]
";

/// Line B's plan position as a one-position line on dev, and a pi seat on the same model, so the
/// pass has a second line to agree with.
const RIGS: &str = "{
  rigs = {
    rig-om = { harness = \"omp\", model = \"claude-opus-5-5\", provider = \"anthropic\" },
    rig-pi = { harness = \"pi\", model = \"claude-opus-5-5\", provider = \"anthropic\" },
  },
}
";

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

fn branch_file(w: &World, branch: &str, path: &str) -> Option<String> {
    let out = Command::new("git")
        .current_dir(w.data_bare())
        .args(["show", &format!("refs/heads/{branch}:{path}")])
        .output()
        .unwrap();
    out.status.success().then(|| String::from_utf8_lossy(&out.stdout).to_string())
}

fn branch_tree(w: &World, branch: &str) -> Vec<String> {
    git(&w.data_bare(), &["ls-tree", "-r", "--name-only", &format!("refs/heads/{branch}")]).lines().map(String::from).collect()
}

/// The one pushed part 1 branch of `rig`.
fn the_branch(w: &World, rig: &str) -> String {
    let b: Vec<String> =
        git(&w.data_bare(), &["for-each-ref", "--format=%(refname:short)", &format!("refs/heads/solve/day-05-part-1-{rig}-*")])
            .lines()
            .map(String::from)
            .collect();
    assert_eq!(b.len(), 1, "one part 1 branch of {rig} expected: {b:?}\n{}", controller_log(w));
    b[0].clone()
}

/// The solver row committed on `rig`'s branch.
fn committed_row(w: &World, rig: &str) -> serde_json::Value {
    let branch = the_branch(w, rig);
    for p in branch_tree(w, &branch).iter().filter(|p| p.contains("records/") && p.ends_with(".jsonl")) {
        for line in branch_file(w, &branch, p).unwrap().lines().filter(|l| !l.trim().is_empty()) {
            let r: serde_json::Value = serde_json::from_str(line).expect("a row is JSON");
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

/// One pass of the controller over day 5 part 1, with omp's recorded stream and both versions
/// scripted, shared by every test here.
fn world() -> &'static World {
    static WORLD: OnceLock<World> = OnceLock::new();
    WORLD.get_or_init(|| {
        let mut w = World::new("omp-on-dev");
        fs::write(w.fake.join(format!("stream.{OMP_KEY}")), OMP).unwrap();
        fs::write(w.fake.join("version.omp.out"), "omp/19.1.1\n").unwrap();
        fs::write(w.fake.join("version.pi.out"), "0.73.1\n").unwrap();
        part_issue(&mut w, 12, 1);
        w.run_ok(&[]);
        w
    })
}

/// A rig container as the fake kept it: its argv and the directory holding its mounts' copies.
fn seat(w: &World, key: &str) -> (Vec<String>, PathBuf) {
    let dir = w.fake.join(format!("seat.{key}"));
    assert!(dir.is_dir(), "no rig container with {key}: {}\n{}", w.log("rigs.log"), controller_log(w));
    (read_argv(&dir.join("argv")), dir)
}

/// The image of a rig container: the word before the harness's own `-p`.
fn image_of(argv: &[String], harness: &str) -> String {
    let at = argv.windows(2).position(|p| p[0] == harness && p[1] == "-p").unwrap_or_else(|| panic!("no {harness} -p in {argv:?}"));
    argv[at - 1].clone()
}

// ---- the image ----------------------------------------------------------------------------------

#[test]
fn an_omp_seat_on_dev_runs_in_the_omp_image_and_a_pi_seat_in_the_puzzle_image() {
    let w = world();
    let (om, _) = seat(w, OMP_KEY);
    assert_eq!(image_of(&om, "omp"), OMP_IMAGE, "{om:?}");
    let (pi, _) = seat(w, "key-rig-pi");
    assert_eq!(image_of(&pi, "pi"), PUZZLE_IMAGE, "the other lines' image stays as it is: {pi:?}");
}

#[test]
fn omps_version_is_read_in_the_omp_image_and_pis_in_the_puzzle_image() {
    let w = world();
    let log = w.log("version.log");
    assert!(log.lines().any(|l| l == format!("VERSION {OMP_IMAGE} omp")), "omp --version in {OMP_IMAGE}:\n{log}");
    assert!(log.lines().any(|l| l == format!("VERSION {PUZZLE_IMAGE} pi")), "pi --version in {PUZZLE_IMAGE}:\n{log}");
    assert_eq!(committed_row(w, "rig-om")["harness_version"], "19.1.1", "{}", controller_log(w));
}

// ---- models.yml and the key ------------------------------------------------------------------------

#[test]
fn an_omp_seat_on_dev_finds_models_yml_naming_the_proxy_with_the_lines_key_from_the_env_file() {
    let w = world();
    let (argv, kept) = seat(w, OMP_KEY);
    let homes = homes(&argv);
    assert_eq!(homes.len(), 1, "one mount at {OMP_HOME}: {:?}", mounts(&argv));
    assert!(!homes[0].readonly, "a writable omp home: {:?}", homes[0]);
    let text = models_text(&argv, &kept);
    assert!(!text.contains(OMP_KEY), "no key in the file:\n{text}");
    let (name, entry) = the_provider(&text);
    assert_eq!(entry["api"], "openai-completions", "{text}");
    assert!(is_proxy(entry["baseUrl"].as_str().unwrap_or_default(), PROXY), "the proxy:\n{text}");
    assert_eq!(model_ids(&entry), ["claude-opus-5-5"], "{text}");
    let var = entry["apiKey"].as_str().unwrap_or_default();
    assert!(is_var_name(var), "apiKey names a variable: {var:?}");
    let at = omp_at(&argv).expect("omp's command");
    assert!(envs(&argv[..at]).contains(&format!("{var}={OMP_KEY}")), "{var} holds LITELLM_KEY_RIG_OM's value: {argv:?}");
    assert_eq!(value_of(&argv[at..], "--model"), Some(format!("{name}/claude-opus-5-5").as_str()), "{argv:?}");
}

#[test]
fn an_omp_seat_on_dev_gets_its_lines_key_once_and_nothing_of_the_controllers_environment() {
    let w = world();
    let (argv, _) = seat(w, OMP_KEY);
    let at = omp_at(&argv).expect("omp's command");
    let envs = envs(&argv[..at]);
    assert_eq!(envs.iter().filter(|e| e.ends_with(&format!("={OMP_KEY}"))).count(), 1, "{envs:?}");
    assert!(envs.iter().all(|e| e.split_once('=').is_some_and(|(n, _)| !n.is_empty())), "every variable has its value: {envs:?}");
    assert!(!argv.iter().any(|a| a == "--env-file" || a.starts_with("--env-file=")), "{argv:?}");
    let joined = argv.join(" ");
    for banned in ["leak-", "key-validator", "key-rig-pi", "GH_TOKEN", "GITHUB_TOKEN", "SECRET_SENTINEL", "docker.sock", ".config/gh"] {
        assert!(!joined.contains(banned), "{banned} reaches the omp seat: {joined}");
    }
}

// ---- the row ----------------------------------------------------------------------------------------

#[test]
fn the_row_of_an_omp_seat_on_dev_holds_the_streams_tokens_and_tool_calls() {
    let w = world();
    let row = committed_row(w, "rig-om");
    assert_eq!((row["harness"].as_str(), row["model"].as_str(), row["provider"].as_str()), (Some("omp"), Some("claude-opus-5-5"), Some("anthropic")));
    assert_eq!(row["tokens_input"], 4936, "{}", controller_log(w));
    assert_eq!(row["tokens_cached"], 9683);
    assert_eq!(row["tokens_output"], 120);
    assert_eq!(row["tool_calls"], 2);
}
