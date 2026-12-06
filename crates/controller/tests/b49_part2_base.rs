//! Acceptance tests for B-49 (docs/plan.md#controller), part 2: a part 2 seat starts from its
//! rig's branch for the newest part 1 issue of the same day, and from `main` when that branch is
//! gone (the gate merges the submitted rig's branch and deletes it). It never starts from an
//! older issue's branch. Standard library, `factory-core` and `serde_json`, with the fakes of
//! B-31 (the real `controller` binary runs against a fake `gh` and `docker` on its PATH and real
//! `git` over local bare repositories). The puzzle: "double the number".
//!
//! The newest part 1 issue is the one the data repo's issues and `main`'s run records both name:
//! these tests seed a closed part 1 issue on the issue thread for it, and, when the gate merged
//! its branch, the `2026/records/day-05-part-1-iN-<rig>-r1.jsonl` record on `main`.
#![allow(dead_code)]

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use factory_core::{PuzzleIssue, ResultComment, RigConfig, Verdict};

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


// ---- part 2 seats -----------------------------------------------------------------------------

/// The files a rig's part 1 run `issue` leaves: its crate, its run directory and its record.
fn part1_files(rig: &str, issue: u64, tag: &str) -> Vec<(String, String)> {
    let c = crate_path(rig);
    let id = format!("day-05-part-1-i{issue}-{rig}-r1");
    vec![
        (format!("{c}/Cargo.toml"), "[workspace]\nmembers = [\"day05\"]\n".to_string()),
        (format!("{c}/day05/src/part1.rs"), format!("// {rig} part 1 {tag}\n")),
        (format!("{c}/PLAN.md"), format!("plan of {rig}, {tag}\n")),
        (format!("{c}/TRANSCRIPT.md"), format!("transcript of {rig}, {tag}\n")),
        (format!("2026/runs/{id}/stream.jsonl"), format!("{{\"tag\":\"{tag}\"}}\n")),
        (format!("2026/records/{id}.jsonl"), format!("{{\"rig\":\"{rig}\",\"role\":\"solver\",\"tag\":\"{tag}\"}}\n")),
    ]
}

fn seed_part1_branch(w: &World, rig: &str, issue: u64, tag: &str) -> String {
    let branch = controller::solve_branch(5, 1, rig, issue, 1);
    let files = part1_files(rig, issue, tag);
    let refs: Vec<(&str, &str)> = files.iter().map(|(a, b)| (a.as_str(), b.as_str())).collect();
    seed_branch(w, &branch, &refs);
    branch
}

/// The gate's merge of a branch: squashed into `main`, and the branch deleted.
fn gate_merges_and_deletes(w: &World, branch: &str) {
    let d = clone_of(w);
    git(&d, &["merge", "-q", "--squash", &format!("origin/{branch}")]);
    git(&d, &["commit", "-q", "-m", &format!("squash {branch}")]);
    git(&d, &["push", "-q", "origin", "HEAD:main"]);
    git(&w.data_bare(), &["update-ref", "-d", &format!("refs/heads/{branch}")]);
}

fn main_hash(w: &World) -> String {
    git(&w.data_bare(), &["rev-parse", "refs/heads/main"])
}

fn tip(w: &World, branch: &str) -> String {
    git(&w.data_bare(), &["rev-parse", &format!("refs/heads/{branch}")])
}

fn parent_of(w: &World, branch: &str) -> String {
    git(&w.data_bare(), &["rev-parse", &format!("refs/heads/{branch}^")])
}

/// What the rig found in its workspace at `path`.
fn found(w: &World, rig: &str, path: &str) -> Option<String> {
    fs::read_to_string(w.fake.join(format!("ws.key-{rig}")).join(path)).ok()
}

fn closed_part1_issues(w: &mut World) {
    for n in [6, 12] {
        part_issue(w, n, 1);
        close_issue(w, n);
    }
}

// ---- tests ------------------------------------------------------------------------------------

#[test]
fn a_part_2_seat_whose_part_1_branch_the_gate_merged_and_deleted_starts_from_main_not_an_older_issues_branch() {
    let mut w = World::new("part2-from-main");
    closed_part1_issues(&mut w);
    let mut stale = Vec::new();
    for rig in rig_names() {
        stale.push((rig.clone(), seed_part1_branch(&w, &rig, 6, "stale")));
    }
    for rig in rig_names() {
        let b = seed_part1_branch(&w, &rig, 12, "merged");
        gate_merges_and_deletes(&w, &b);
        assert!(solve_branches(&w, 1, &rig).iter().all(|b| b.contains("-i6-")), "only the old branch of {rig} is left");
    }
    part_issue(&mut w, 21, 2);
    let main_before = main_hash(&w);
    w.run_ok(&[]);

    for (rig, old) in &stale {
        let b = the_branch(&w, 2, rig);
        assert_eq!(parent_of(&w, &b), main_before, "{rig}'s part 2 branch {b} starts from main as the round found it");
        assert!(!is_ancestor(&w, &format!("refs/heads/{old}"), &format!("refs/heads/{b}")), "{rig}: {b} descends from the older issue's {old}");
        assert_eq!(
            found(&w, rig, "day05/src/part1.rs"),
            Some(format!("// {rig} part 1 merged\n")),
            "{rig}'s workspace holds the part 1 crate that is on main"
        );
    }
}

#[test]
fn a_part_2_branch_merges_into_a_main_that_holds_the_gates_merge_of_its_part_1_crate() {
    let mut w = World::new("part2-merges");
    closed_part1_issues(&mut w);
    for rig in rig_names() {
        seed_part1_branch(&w, &rig, 6, "stale");
    }
    for rig in rig_names() {
        let b = seed_part1_branch(&w, &rig, 12, "merged");
        gate_merges_and_deletes(&w, &b);
    }
    part_issue(&mut w, 21, 2);
    w.run_ok(&[]);
    accept_all(&mut w, 21);
    let _ = w.run(&[]);

    for rig in rig_names() {
        let b = the_branch(&w, 2, &rig);
        assert!(on_main(&w, &b), "{rig}'s part 2 branch {b} merged into main: {}", controller_log(&w));
        let c = crate_path(&rig);
        assert_eq!(main_file(&w, &format!("{c}/day05/src/part1.rs")), Some(format!("// {rig} part 1 merged\n")), "{rig}");
        assert!(main_file(&w, &format!("{c}/day05/src/main.rs")).is_some(), "{rig}'s part 2 code reached main");
    }
}

#[test]
fn a_part_2_seat_starts_from_its_part_1_branch_when_it_is_there_and_from_main_when_it_is_gone() {
    let mut w = World::new("part2-mixed");
    closed_part1_issues(&mut w);
    let old_a = seed_part1_branch(&w, "rig-a", 6, "stale");
    let new_a = seed_part1_branch(&w, "rig-a", 12, "newest");
    let old_b = seed_part1_branch(&w, "rig-b", 6, "stale");
    let new_b = seed_part1_branch(&w, "rig-b", 12, "merged");
    gate_merges_and_deletes(&w, &new_b);
    part_issue(&mut w, 21, 2);
    let (tip_a, main_before) = (tip(&w, &new_a), main_hash(&w));
    w.run_ok(&[]);

    // rig-a: its part 1 branch for the newest issue is there, so the seat starts from it.
    let a = the_branch(&w, 2, "rig-a");
    assert_eq!(parent_of(&w, &a), tip_a, "rig-a's part 2 branch starts from {new_a}");
    assert!(!is_ancestor(&w, &format!("refs/heads/{old_a}"), &format!("refs/heads/{a}")), "{a} descends from {old_a}");
    assert_eq!(found(&w, "rig-a", "day05/src/part1.rs"), Some("// rig-a part 1 newest\n".into()));

    // rig-b: the newest part 1 branch is gone, merged into main; the older one stays unused.
    let b = the_branch(&w, 2, "rig-b");
    assert_eq!(parent_of(&w, &b), main_before, "rig-b's part 2 branch starts from main, not from {old_b}");
    assert!(!is_ancestor(&w, &format!("refs/heads/{old_b}"), &format!("refs/heads/{b}")), "{b} descends from {old_b}");
    assert_eq!(found(&w, "rig-b", "day05/src/part1.rs"), Some("// rig-b part 1 merged\n".into()));
}
