//! Acceptance tests for B-51 (docs/plan.md#explainer): the explainer runs alongside the next
//! puzzle. The pass starts the explainer's container detached (`docker run -d`, a name, no
//! `--rm`), records its name in the part's marker and goes on; a later pass looks at it with
//! `docker inspect`, stops it past its wall limit or token budget, and once it has ended saves
//! its log (`docker logs`) as `stream.jsonl`, writes the row, publishes, marks the part
//! published and removes the container. One explainer runs at a time. The closed pass advances
//! a started explainer and starts none; a pass with `STOP` set does the same.
//! Standard library, `factory-core`, `serde_json` and `controller`'s `explainer` and `usage`,
//! with the fakes of B-39: the real `controller` binary runs passes against a fake `gh` and
//! `docker` on its PATH and real `git` over local bare repositories.
//!
//! The spec names no interfaces for the detached container, so these tests fix them:
//!
//! * The fake `docker` keeps each detached container in `$F/ctr/<name>/`: `status`
//!   (`running`, `exited` or `gone`), `started`, `finished`, `exit`, `logs`, and the `ev` and
//!   `out` directories of its mounts. `docker run -d` records the name and returns at once;
//!   `docker inspect NAME` prints the JSON array of the real command (with `State.Status`,
//!   `Running`, `ExitCode`, `StartedAt`, `FinishedAt`), or honours a `--format` of the common
//!   `{{.State.X}}` and `{{json .State}}` forms, and fails for a gone container;
//!   `docker logs NAME` prints `logs`, and fails for a gone one; `docker kill NAME` ends a
//!   running container; `docker rm NAME` makes it gone. Every call is in `docker.log`; kill, stop
//!   and rm are also in `docker-stop.log`. The container's name is the last argument of each.
//! * The test plays the container: it sets the state files, and writes the files the explainer
//!   would put in `out` by running `bin/gen-explainer EV OUT`.
//! * The marker `state/explainer-<slug>.json` holds the container's name as text.
//! * A container gone with no log is recorded on `records/explainer.jsonl` with a `status`
//!   that begins `failed` and `"explanation": "missing"`, as B-41 words a missing explanation.
//! * The explainer's model, key, image and limits are the explainer role's in the fixture's
//!   `config/rigs.toml` and `config/classes.toml` (B-88), `EXPLAINER_MODEL` here.
//!
//! The puzzle: "double the number". Examples 3 -> 6 and 10 -> 20, real input 21 -> 42.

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
lastarg=
for a in "$@"; do lastarg=$a; done
now_iso() { date -u +%Y-%m-%dT%H:%M:%S.000000000Z; }
case "$cmd" in
  kill|stop|rm)
    echo "$cmd $*" >> $F/docker-stop.log
    d=$F/ctr/$lastarg
    if [ -d "$d" ]; then
      case "$cmd" in
        kill|stop) if [ "$(cat $d/status)" = running ]; then echo exited > $d/status; now_iso > $d/finished; echo 137 > $d/exit; fi;;
        rm) echo gone > $d/status;;
      esac
    fi
    exit 0;;
  inspect)
    d=$F/ctr/$lastarg
    fmt=; prev=
    for a in "$@"; do
      case "$prev" in --format|-f) fmt=$a;; esac
      case "$a" in --format=*) fmt=${a#--format=};; esac
      prev=$a
    done
    if [ ! -d "$d" ] || [ "$(cat $d/status)" = gone ]; then
      echo "Error: No such object: $lastarg" >&2
      [ -z "$fmt" ] && echo '[]'
      exit 1
    fi
    st=$(cat $d/status); started=$(cat $d/started)
    if [ "$st" = running ]; then running=true; status=running; finished=0001-01-01T00:00:00Z; code=0
    else running=false; status=exited; finished=$(cat $d/finished); code=$(cat $d/exit); fi
    state="{\"Status\":\"$status\",\"Running\":$running,\"Paused\":false,\"Restarting\":false,\"OOMKilled\":false,\"Dead\":false,\"Pid\":1,\"ExitCode\":$code,\"Error\":\"\",\"StartedAt\":\"$started\",\"FinishedAt\":\"$finished\"}"
    obj="{\"Id\":\"0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef\",\"Name\":\"/$lastarg\",\"State\":$state}"
    if [ -n "$fmt" ]; then
      printf '%s\n' "$fmt" | sed \
        -e "s|{{ *json \.State *}}|$state|g" \
        -e "s|{{ *json \. *}}|$obj|g" \
        -e "s|{{ *\.State\.Status *}}|$status|g" \
        -e "s|{{ *\.State\.Running *}}|$running|g" \
        -e "s|{{ *\.State\.ExitCode *}}|$code|g" \
        -e "s|{{ *\.State\.StartedAt *}}|$started|g" \
        -e "s|{{ *\.State\.FinishedAt *}}|$finished|g" \
        -e "s|{{ *\.Name *}}|/$lastarg|g"
    else
      printf '[%s]\n' "$obj"
    fi
    exit 0;;
  logs)
    d=$F/ctr/$lastarg
    if [ ! -d "$d" ] || [ "$(cat $d/status)" = gone ]; then echo "Error: No such container: $lastarg" >&2; exit 1; fi
    [ -f "$d/logs" ] && cat "$d/logs"
    exit 0;;
  run) ;;
  *) exit 0;;
esac
ws=; sol=; cs=; pz=; key=; nonet=0; prev=; ev=; out=; detached=0; cname=
for a in "$@"; do
  case "$a" in
    *dst=/evidence*) ev=${a#*src=}; ev=${ev%%,*};;
    *dst=/out*) out=${a#*src=}; out=${out%%,*};;
    *dst=/work*) ws=${a#*src=}; ws=${ws%%,*};;
    *dst=/solution*) sol=${a#*src=}; sol=${sol%%,*};;
    *dst=/case*) cs=${a#*src=}; cs=${cs%%,*};;
    *dst=/puzzle*) pz=${a#*src=}; pz=${pz%%,*};;
    *_API_KEY=*) key=${a#*=};;
    -d|--detach) detached=1;;
  esac
  [ "$prev" = "--name" ] && cname=$a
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

# The explainer.
if [ "$key" = key-explainer ]; then
  if [ "$detached" = 1 ]; then
    [ -n "$cname" ] && [ -n "$ev" ] && [ -n "$out" ] || { echo "NOMOUNTS $*" >> $F/explainer.log; exit 4; }
    d=$F/ctr/$cname
    mkdir -p "$d"
    echo running > $d/status
    now_iso > $d/started
    echo "$ev" > $d/ev
    echo "$out" > $d/out
    echo "$cname" >> $F/explainer-names
    echo 0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef
    exit 0
  fi
  # Run in the foreground, as before B-51: files out at once.
  echo "SYNC $*" >> $F/explainer.log
  printf '%s\n' '{"type":"system","subtype":"init"}'
  [ -n "$ev" ] && [ -n "$out" ] && $F/bin/gen-explainer "$ev" "$out"
  printf '%s\n' '{"type":"result","subtype":"success"}'
  exit 0
fi

# A rig container: the validator or a solver, by its proxy key.
[ -n "$key" ] && [ -n "$ws" ] || exit 4
mkdir -p $F/prompts
cat > $F/prompts/$key.$$
case "$key" in key-validator) role=validator;; *) role=solver;; esac
echo "RIG $key $role" >> $F/rigs.log
if ! grep -q "Double the number" "$pz/puzzle.md" 2>/dev/null; then echo "NOPUZZLE $key" >> $F/rigs.log; exit 3; fi
rm -rf "$F/ws.$key"; mkdir -p "$F/ws.$key"
cp -R "$ws/." "$F/ws.$key/" 2>/dev/null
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
  cp "$F/plan.default" "$ws/PLAN.md"
  printf 'target/\n' > "$ws/.gitignore"
  sol="$ws/solution.sh"
  { echo '#!/bin/sh'; echo '[ -n "$FAKE_IN_DOCKER" ] || echo host >> __F__/host-ran'; } > "$sol"
  if [ -f "$F/sol.$key" ]; then cat "$F/sol.$key" >> "$sol"
  else echo 'read n < input.txt; echo $((n * 2))' >> "$sol"; fi
  chmod +x "$sol"
fi
touch "$F/done.$key"
printf '%s\n' '{"type":"result","subtype":"success"}'
exit 0
"##;

/// What the explainer container writes under `/out`, from the evidence it finds. Run by the
/// test when it plays the container's work.
const GEN_EXPLAINER: &str = r##"#!/bin/sh
ev=$1; out=$2
links=
root=
for rel in $(cd "$ev" && find . -type d -path '*/rigs/*/day-05' | sed 's|^\./||' | sort); do
  rig=$(basename $(dirname $rel))
  root=${rel%/rigs/*}
  mkdir -p "$out/$rel"
  cat > "$out/$rel/DECISION.md" <<'EOT'
---
principle: shift @RIG@
category: number theory
catalog_version: 1
---

# Decision record, @RIG@

## Cues

The text says to double the number, `PLAN.md:1`.

## Design decisions

It reads the input and doubles it, `D1`, `day05/src/main.rs:1`, `T1`.

## Alternatives

A lookup table was set aside, `D2`.

## Departures

None from the plan, `D1`.

## Tests and self-test

The suite passed, `D1`.

## Limits

The transcript shows nothing of reasoning it withheld.
EOT
  sed -e "s/@RIG@/$rig/g" "$out/$rel/DECISION.md" > "$out/$rel/D.tmp" && mv "$out/$rel/D.tmp" "$out/$rel/DECISION.md"
  links="$links
- [$rig](../rigs/$rig/day-05/DECISION.md)"
done
mkdir -p "$out/$root/book"
{
  printf '# Day 5: Doubling\n\n## Part 1\n\nDoubling is a shift.\n\n'
  printf '%s\n' '```mermaid' 'flowchart LR' '  A[input] --> B[double] --> C[answer]' '```' ''
  printf '%s\n' '```mermaid' 'flowchart TD' '  X[read] --> Y[print]' '```' ''
  printf '%s\n' "$links"
} > "$out/$root/book/day-05.md"
printf '%s\n' '# The book' '' '## By day' '' '- [Day 5: Doubling](day-05.md)' '' '## By category' '' '### number theory' '' '- [Day 5: Doubling](day-05.md)' > "$out/$root/book/README.md"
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
        let root = std::env::temp_dir().join(format!("b51-{}-{}-{name}", std::process::id(), N.fetch_add(1, Ordering::SeqCst)));
        let _ = fs::remove_dir_all(&root);
        let (fake, home, af, remotes) =
            (root.join("fake"), root.join("home"), root.join("af"), root.join("remotes"));
        for d in [&fake, &home, &af, &remotes, &fake.join("bin"), &fake.join("gh"), &home.join(".config/agent-factory"), &af.join("config")] {
            fs::create_dir_all(d).unwrap();
        }
        script(&fake.join("bin/gh"), FAKE_GH, &fake, &remotes);
        script(&fake.join("bin/docker"), FAKE_DOCKER, &fake, &remotes);
        script(&fake.join("bin/gen-explainer"), GEN_EXPLAINER, &fake, &remotes);

        // The two repositories GitHub would hold.
        let rigs_toml = THREE_RIGS.to_string();
        fs::write(af.join("config/rigs.toml"), &rigs_toml).unwrap();
        fs::write(af.join("config/classes.toml"), CLASSES).unwrap();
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
        let mut env = String::from("LITELLM_KEY_VALIDATOR=key-validator\nLITELLM_KEY_EXPLAINER=key-explainer\n");
        fs::write(fake.join("plan.default"), DEFAULT_PLAN).unwrap();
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

    /// The world's `config/rigs.toml` with `extra` (such as `wall_seconds = 2`) on the explainer's role.
    fn explainer_limits(&self, extra: &str) {
        let rigs = THREE_RIGS.replace(
            "key = \"LITELLM_KEY_EXPLAINER\" }",
            &format!("key = \"LITELLM_KEY_EXPLAINER\", {extra} }}"),
        );
        fs::write(self.af.join("config/rigs.toml"), rigs).unwrap();
    }
}

const DEFAULT_PLAN: &str = "---\nprinciple: doubling\ncategory: number theory\ncues:\n  - \"Double the number\"\n---\n\n# Plan\n\n## Reasoning\n\nThe text says double.\n\n## Decisions\n\n### D1: chose u64\n\nWhy: the input is small.\n\n### D2: no table\n\nSet aside: a lookup table.\n\n## Self-test\n\nAll tests ran.\n";

/// These tests script three rigs, so they carry their own rig list and run the controller from
/// the world's AF_HOME, where it finds this list. A rig added to config/rigs.toml changes nothing.
const THREE_RIGS: &str = "{
  rigs = {
    rig-a = { harness = \"claude-code\", model = \"claude-opus-5-5\", provider = \"anthropic\" },
    rig-b = { harness = \"pi\", model = \"claude-opus-5-5\", provider = \"anthropic\" },
    rig-c = { harness = \"pi\", model = \"coder\", provider = \"litellm\" },
  },
  roles = {
    validator = { class = \"claude-code-sonnet\", provider = \"anthropic\", key = \"LITELLM_KEY_VALIDATOR\" },
    explainer = { class = \"claude-code-fable\", provider = \"anthropic\", key = \"LITELLM_KEY_EXPLAINER\" },
  },
}
";

/// The image each harness runs in, and the classes of the validator's and the explainer's roles.
const CLASSES: &str = "[images]
claude-code = \"af-puzzle:stage0\"
pi = \"af-puzzle:stage0\"

[classes]
claude-code-sonnet = { harness = \"claude-code\", model = \"claude-sonnet-5-5\" }
claude-code-fable = { harness = \"claude-code\", model = \"claude-fable-5-2\" }
";

/// The model of the explainer role's class.
const EXPLAINER_MODEL: &str = "claude-fable-5-2";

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

fn result_of(w: &World, rig: &str) -> ResultComment {
    w.new_results().into_iter().find(|r| r.rig == rig).unwrap_or_else(|| panic!("no result comment of {rig}"))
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


// ---- helpers for the detached explainer ----------------------------------------------------------

const RIGS: [&str; 3] = ["rig-a", "rig-b", "rig-c"];

/// A world with the live issue and rig-a and rig-b right, rig-c crashing on the real input (B-59: two lines must print an answer).
fn live_world(name: &str) -> World {
    let mut w = World::new(name);
    live_issue(&mut w);
    // B-59: an answer ships only when two lines print it, so rig-b agrees with rig-a.
    behave(&w, "rig-b", "read n < input.txt; echo $((n * 2))");
    behave(&w, "rig-c", CRASH_ON_REAL);
    w
}


/// Solver rows of `rig` on `$AF_HOME/records/puzzle.jsonl` that hold `key`.
fn rows_with(w: &World, rig: &str, key: &str) -> Vec<serde_json::Value> {
    puzzle_rows(w).into_iter().filter(|r| r["rig"] == rig && r["role"] == "solver" && r.get(key).is_some()).collect()
}

fn decision_flag(w: &World, rig: &str, key: &str) -> bool {
    let rows = rows_with(w, rig, key);
    assert!(!rows.is_empty(), "no row of {rig} holds {key}: {:?}", puzzle_rows(w));
    let first = rows[0][key].as_bool().unwrap_or_else(|| panic!("{key} is a bool in {}", rows[0]));
    for r in &rows {
        assert_eq!(r[key].as_bool(), Some(first), "the rows of {rig} disagree on {key}");
    }
    first
}



/// The log of a finished container: two assistant turns with a tool call each, then the result.
const LOG_OK: &str = concat!(
    "{\"type\":\"system\",\"subtype\":\"init\"}\n",
    "{\"type\":\"assistant\",\"message\":{\"id\":\"m1\",\"content\":[{\"type\":\"tool_use\",\"id\":\"t1\",\"name\":\"Read\",\"input\":{}}],\"usage\":{\"input_tokens\":10,\"output_tokens\":20}}}\n",
    "{\"type\":\"assistant\",\"message\":{\"id\":\"m2\",\"content\":[{\"type\":\"tool_use\",\"id\":\"t2\",\"name\":\"Write\",\"input\":{}}],\"usage\":{\"input_tokens\":10,\"output_tokens\":20}}}\n",
    "{\"type\":\"result\",\"subtype\":\"success\",\"duration_api_ms\":4000,\"total_cost_usd\":99.0,\"usage\":{\"input_tokens\":1000,\"cache_creation_input_tokens\":200,\"cache_read_input_tokens\":30000,\"output_tokens\":8000}}\n",
);

/// A log still being written: one turn of 15 tokens.
const LOG_SMALL: &str = concat!(
    "{\"type\":\"system\",\"subtype\":\"init\"}\n",
    "{\"type\":\"assistant\",\"message\":{\"id\":\"m1\",\"content\":[],\"usage\":{\"input_tokens\":5,\"output_tokens\":10}}}\n",
);

/// A log whose tokens, 600, pass the budget of 100 the tests set.
const LOG_BIG: &str = concat!(
    "{\"type\":\"system\",\"subtype\":\"init\"}\n",
    "{\"type\":\"assistant\",\"message\":{\"id\":\"m1\",\"content\":[],\"usage\":{\"input_tokens\":400,\"output_tokens\":200}}}\n",
);

const STARTED: &str = "2026-12-06T10:00:00.000000000Z";
const FINISHED: &str = "2026-12-06T10:07:30.000000000Z";

fn two_parts(name: &str) -> World {
    let mut w = live_world(name);
    part2_issue(&mut w, 13);
    w
}

fn epoch_now() -> f64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs_f64()
}

/// A time as the Docker daemon prints it, nine fractional digits.
fn docker_time(epoch: f64) -> String {
    let s = controller::usage::utc_rfc3339(epoch);
    format!("{}000000Z", &s[..s.len() - 1])
}

fn docker_lines(w: &World) -> Vec<String> {
    w.log("docker.log").lines().map(String::from).collect()
}

/// The `docker run` lines of the explainer.
fn explainer_runs(w: &World) -> Vec<String> {
    docker_lines(w).into_iter().filter(|l| l.starts_with("run ") && l.contains("key-explainer")).collect()
}

/// The names of the explainer containers started, oldest first.
fn names(w: &World) -> Vec<String> {
    w.log("explainer-names").lines().map(String::from).collect()
}

fn ctr(w: &World, name: &str) -> PathBuf {
    w.fake.join("ctr").join(name)
}

fn ctr_status(w: &World, name: &str) -> String {
    fs::read_to_string(ctr(w, name).join("status")).unwrap_or_default().trim().to_string()
}

fn set_ctr(w: &World, name: &str, file: &str, text: &str) {
    fs::write(ctr(w, name).join(file), text).unwrap();
}

/// The container ends: its state, its times, its exit code and its log, and, when `files`, the
/// files the explainer wrote under `/out`.
fn play_exit(w: &World, name: &str, code: i32, started: &str, finished: &str, log: &str, files: bool) {
    set_ctr(w, name, "status", "exited\n");
    set_ctr(w, name, "started", &format!("{started}\n"));
    set_ctr(w, name, "finished", &format!("{finished}\n"));
    set_ctr(w, name, "exit", &format!("{code}\n"));
    set_ctr(w, name, "logs", log);
    if files {
        let ev = fs::read_to_string(ctr(w, name).join("ev")).unwrap();
        let out = fs::read_to_string(ctr(w, name).join("out")).unwrap();
        let ok = Command::new("sh")
            .arg(w.fake.join("bin/gen-explainer"))
            .arg(ev.trim())
            .arg(out.trim())
            .status()
            .unwrap()
            .success();
        assert!(ok, "the fake explainer could not write its files for {name}");
    }
}

/// Lines of `docker.log` that name the container.
fn lines_naming(w: &World, name: &str) -> Vec<String> {
    docker_lines(w).into_iter().filter(|l| l.split_whitespace().any(|t| t == name)).collect()
}

fn stops_naming(w: &World, verb: &str, name: &str) -> usize {
    w.log("docker-stop.log").lines().filter(|l| l.split_whitespace().next() == Some(verb) && l.split_whitespace().last() == Some(name)).count()
}

fn explainer_rows(w: &World) -> Vec<serde_json::Value> {
    rows_of(&fs::read_to_string(w.af.join("records/explainer.jsonl")).unwrap_or_default())
}

fn markers(w: &World) -> Vec<(String, String)> {
    let mut v: Vec<(String, String)> = fs::read_dir(w.af.join("state"))
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| {
            let n = e.file_name().to_string_lossy().to_string();
            n.starts_with("explainer-") && n.ends_with(".json")
        })
        .map(|e| (e.file_name().to_string_lossy().to_string(), fs::read_to_string(e.path()).unwrap()))
        .collect();
    v.sort();
    v
}

fn marker_published(text: &str) -> bool {
    serde_json::from_str::<serde_json::Value>(text).unwrap()["published"] == true
}

/// Every `stream.jsonl` saved under an explainer's run directory in `records/`.
fn explain_streams(w: &World) -> Vec<String> {
    fs::read_dir(w.af.join("records"))
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.file_name().to_string_lossy().contains("-explain-"))
        .filter_map(|e| fs::read_to_string(e.path().join("stream.jsonl")).ok())
        .collect()
}

fn explanation_on_main(w: &World) -> bool {
    main_tree(w).iter().any(|p| p == "2026/book/day-05.md")
}

fn rig_runs(w: &World, key: &str) -> usize {
    docker_lines(w).iter().filter(|l| l.starts_with("run ") && l.contains(key) && !l.contains("key-explainer")).count()
}

/// The first explainer container of the world was started with `docker run -d` and no `--rm`.
fn assert_detached(w: &World) {
    let runs = explainer_runs(w);
    assert!(!runs.is_empty(), "no explainer container started:\n{}", w.log("docker.log"));
    let toks: Vec<&str> = runs[0].split_whitespace().collect();
    assert!(toks.contains(&"-d"), "the explainer's container is detached with -d: {}", runs[0]);
    assert!(!toks.contains(&"--rm"), "a detached explainer container is not --rm: {}", runs[0]);
}

/// Pass one of a world: the first explainer starts detached. Returns its name.
fn start_first(w: &World) -> String {
    w.run_ok(&[]);
    assert_detached(w);
    let runs = explainer_runs(w);
    assert_eq!(runs.len(), 1, "the pass started one explainer container: {runs:?}\n{}", w.log("docker.log"));
    let toks: Vec<&str> = runs[0].split_whitespace().collect();
    assert!(toks.contains(&"-d"), "the explainer's container is detached with -d: {}", runs[0]);
    assert!(!toks.contains(&"--rm"), "a detached explainer container is not --rm: {}", runs[0]);
    let n = names(w);
    assert_eq!(n.len(), 1, "{n:?}");
    n[0].clone()
}

// ---- starting it -------------------------------------------------------------------------------

#[test]
fn a_pass_starts_the_explainer_detached_and_goes_on_to_the_second_parts_seats_while_it_runs() {
    let w = two_parts("alongside");
    w.run_ok(&[]);

    assert_detached(&w);
    let runs = explainer_runs(&w);
    assert_eq!(runs.len(), 1, "one explainer container for the pass: {runs:?}");
    let line = &runs[0];
    let toks: Vec<&str> = line.split_whitespace().collect();
    assert_eq!(toks[0], "run", "{line}");
    assert!(toks.contains(&"-d"), "detached with -d: {line}");
    assert!(!toks.contains(&"--rm"), "no --rm on a container the pass collects later: {line}");
    let n = names(&w);
    assert_eq!(n.len(), 1, "{n:?}");
    let pos = toks.iter().position(|t| *t == "--name").expect("--name in the argv");
    assert_eq!(toks[pos + 1], n[0], "{line}");
    assert!(line.contains("ANTHROPIC_API_KEY=key-explainer"), "{line}");
    assert!(line.contains(&format!("--model {}", EXPLAINER_MODEL)), "{line}");
    assert!(line.contains("dst=/evidence,readonly"), "{line}");

    // The pass did not wait: the second part's seats started after the explainer's container,
    // while it still runs.
    let lines = docker_lines(&w);
    let at = lines.iter().position(|l| l.starts_with("run ") && l.contains("key-explainer")).unwrap();
    let last_a = lines.iter().rposition(|l| l.starts_with("run ") && l.contains("key-rig-a")).unwrap();
    assert!(last_a > at, "the second part's rig-a seat started after the explainer's container:\n{}", lines.join("\n"));
    for rig in RIGS {
        assert_eq!(rig_runs(&w, &format!("key-{rig}")), 2, "{rig} ran on part 1 and on part 2: {}", w.log("docker.log"));
    }
    assert_eq!(ctr_status(&w, &n[0]), "running");
    assert!(explainer_rows(&w).is_empty(), "no row while the container runs: {:?}", explainer_rows(&w));
    assert!(!explanation_on_main(&w), "nothing published while it runs");
    assert_eq!(stops_naming(&w, "kill", &n[0]) + stops_naming(&w, "rm", &n[0]), 0, "{}", w.log("docker-stop.log"));
    let m = markers(&w);
    assert_eq!(m.len(), 1, "one marker, the first part's: {m:?}");
    assert!(m[0].1.contains(&n[0]), "the marker names the container: {}", m[0].1);
    assert!(!marker_published(&m[0].1), "{}", m[0].1);
}

// ---- while it runs -----------------------------------------------------------------------------

#[test]
fn a_later_pass_while_the_container_runs_writes_no_row_publishes_nothing_and_leaves_the_marker_unpublished() {
    let w = live_world("running");
    let name = start_first(&w);
    set_ctr(&w, &name, "logs", LOG_SMALL);
    w.run_ok(&[]);
    w.run_ok(&[]);

    assert!(explainer_rows(&w).is_empty(), "{:?}", explainer_rows(&w));
    assert!(!explanation_on_main(&w));
    assert!(pr_heads(&w).iter().all(|h| !h.starts_with("explain/")), "no explanation PR: {:?}", pr_heads(&w));
    let m = markers(&w);
    assert_eq!(m.len(), 1, "{m:?}");
    assert!(!marker_published(&m[0].1), "{}", m[0].1);
    assert!(m[0].1.contains(&name), "{}", m[0].1);
    assert_eq!(explainer_runs(&w).len(), 1, "never a second container");
    assert!(
        lines_naming(&w, &name).iter().any(|l| l.starts_with("inspect ")),
        "a later pass looked at the container by its name:\n{}",
        w.log("docker.log")
    );
    assert_eq!(stops_naming(&w, "kill", &name) + stops_naming(&w, "rm", &name), 0, "{}", w.log("docker-stop.log"));
    assert_eq!(ctr_status(&w, &name), "running");
}

// ---- when it ends ------------------------------------------------------------------------------

#[test]
fn a_pass_after_the_container_exits_saves_its_log_writes_one_row_publishes_and_removes_it() {
    let w = live_world("collect");
    let name = start_first(&w);
    play_exit(&w, &name, 0, STARTED, FINISHED, LOG_OK, true);
    w.run_ok(&[]);

    let rows = explainer_rows(&w);
    assert_eq!(rows.len(), 1, "one row: {rows:?}");
    let row = &rows[0];
    assert_eq!(row["kind"], "explainer", "{row}");
    assert_eq!(row["issue"], 12, "{row}");
    assert_eq!(row["day"], 5, "{row}");
    assert_eq!(row["part"], 1, "{row}");
    assert_eq!(row["status"], "Finished", "{row}");
    assert_eq!(row["turns"], 2, "{row}");
    assert_eq!(row["tool_calls"], 2, "{row}");
    assert_eq!(row["tokens"], 60, "{row}");
    assert_eq!(row["rig"], "explainer", "{row}");
    assert_eq!(row["role"], "explainer", "{row}");
    assert_eq!(row["model"], EXPLAINER_MODEL, "{row}");
    assert_eq!(row["tokens_input"], 1000, "{row}");
    assert_eq!(row["tokens_cached"], 30000, "{row}");
    assert_eq!(row["tokens_output"], 8000, "{row}");
    assert!(row["cost_usd"].as_f64().is_some_and(|c| c > 0.0), "a priced row: {row}");
    assert_eq!(row["started_at"], "2026-12-06T10:00:00.000Z", "the container's own start: {row}");
    assert_eq!(row["ended_at"], "2026-12-06T10:07:30.000Z", "the container's own finish: {row}");
    assert_eq!(row["wall_seconds"].as_f64(), Some(450.0), "{row}");

    let streams = explain_streams(&w);
    assert_eq!(streams.len(), 1, "one stream.jsonl saved under records/: {streams:?}");
    assert_eq!(streams[0].trim_end(), LOG_OK.trim_end(), "the log as docker printed it");

    let tree = main_tree(&w);
    for rig in RIGS {
        for f in ["DECISION.md", "README.md"] {
            let p = format!("{}/{f}", crate_path("2026", rig));
            assert!(tree.contains(&p), "main lacks {p}:\n{}", tree.join("\n"));
        }
    }
    for p in ["2026/book/day-05.md", "2026/book/README.md"] {
        assert!(tree.contains(&p.to_string()), "main lacks {p}");
    }
    assert!(merged_prs(&w) >= 1, "{}", w.log("pr.log"));
    let m = markers(&w);
    assert_eq!(m.len(), 1);
    assert!(marker_published(&m[0].1), "{}", m[0].1);
    assert_eq!(stops_naming(&w, "rm", &name), 1, "the container is removed: {}", w.log("docker-stop.log"));
    assert_eq!(stops_naming(&w, "kill", &name), 0, "{}", w.log("docker-stop.log"));
    assert!(decision_flag(&w, "rig-a", "decision_pointers_ok"), "the checks ran into the rig's row");
}

#[test]
fn a_pass_after_the_part_is_published_does_nothing_for_it() {
    let w = live_world("after-published");
    let name = start_first(&w);
    play_exit(&w, &name, 0, STARTED, FINISHED, LOG_OK, true);
    w.run_ok(&[]);
    assert_eq!(explainer_rows(&w).len(), 1);
    let (docker_before, prs_before, main_before) = (lines_naming(&w, &name).len(), pr_heads(&w).len(), main_hash(&w));
    w.run_ok(&[]);
    w.run_ok(&[]);

    assert_eq!(explainer_rows(&w).len(), 1, "{:?}", explainer_rows(&w));
    assert_eq!(lines_naming(&w, &name).len(), docker_before, "no further call about the container:\n{}", w.log("docker.log"));
    assert_eq!(pr_heads(&w).len(), prs_before);
    assert_eq!(main_hash(&w), main_before);
    assert_eq!(explainer_runs(&w).len(), 1);
    assert_eq!(stops_naming(&w, "rm", &name), 1);
}

// ---- the limits --------------------------------------------------------------------------------

#[test]
fn a_container_past_its_wall_limit_is_stopped_by_a_later_pass_and_recorded_wall_clock() {
    let w = live_world("wall");
    w.explainer_limits("wall_seconds = 2");
    let env: [(&str, &str); 0] = [];
    w.run_ok(&env);
    assert_detached(&w);
    let n = names(&w);
    assert_eq!(n.len(), 1, "{n:?}\n{}", w.log("docker.log"));
    let name = n[0].clone();
    // By the daemon's clock and the controller's alike, it has run past two seconds.
    std::thread::sleep(Duration::from_secs(3));
    set_ctr(&w, &name, "started", &format!("{}\n", docker_time(epoch_now() - 3600.0)));
    set_ctr(&w, &name, "logs", LOG_SMALL);
    w.run_ok(&env);
    w.run_ok(&env);

    assert_eq!(stops_naming(&w, "kill", &name), 1, "stopped once: {}", w.log("docker-stop.log"));
    let rows = explainer_rows(&w);
    assert_eq!(rows.len(), 1, "{rows:?}");
    assert_eq!(rows[0]["status"], "WallClock", "{}", rows[0]);
    assert_eq!(rows[0]["issue"], 12);
    assert_eq!(rows[0]["turns"], 1, "{}", rows[0]);
    assert_eq!(rows[0]["tokens"], 15, "{}", rows[0]);
    assert_eq!(stops_naming(&w, "rm", &name), 1, "{}", w.log("docker-stop.log"));
    assert!(marker_published(&markers(&w)[0].1));
    assert_eq!(explainer_runs(&w).len(), 1);
}

#[test]
fn a_container_whose_log_passes_the_token_budget_is_stopped_by_a_later_pass_and_recorded_token_budget() {
    let w = live_world("tokens");
    w.explainer_limits("tokens = 100");
    let env: [(&str, &str); 0] = [];
    w.run_ok(&env);
    assert_detached(&w);
    let n = names(&w);
    assert_eq!(n.len(), 1, "{n:?}\n{}", w.log("docker.log"));
    let name = n[0].clone();
    set_ctr(&w, &name, "logs", LOG_BIG);
    w.run_ok(&env);
    w.run_ok(&env);

    assert_eq!(stops_naming(&w, "kill", &name), 1, "stopped once: {}", w.log("docker-stop.log"));
    let rows = explainer_rows(&w);
    assert_eq!(rows.len(), 1, "{rows:?}");
    assert_eq!(rows[0]["status"], "TokenBudget", "{}", rows[0]);
    assert_eq!(rows[0]["tokens"], 600, "{}", rows[0]);
    assert_eq!(stops_naming(&w, "rm", &name), 1, "{}", w.log("docker-stop.log"));
    assert!(marker_published(&markers(&w)[0].1));
}

#[test]
fn a_container_under_both_limits_is_not_stopped() {
    let w = live_world("under-limits");
    w.explainer_limits("tokens = 100");
    let env: [(&str, &str); 0] = [];
    w.run_ok(&env);
    assert_detached(&w);
    let name = names(&w).first().cloned().unwrap_or_default();
    assert!(!name.is_empty(), "{}", w.log("docker.log"));
    set_ctr(&w, &name, "logs", LOG_SMALL);
    w.run_ok(&env);

    assert_eq!(stops_naming(&w, "kill", &name), 0, "{}", w.log("docker-stop.log"));
    assert!(explainer_rows(&w).is_empty());
    assert_eq!(ctr_status(&w, &name), "running");
}

// ---- gone --------------------------------------------------------------------------------------

#[test]
fn a_container_gone_with_no_log_is_recorded_failed_with_the_explanation_missing_and_nothing_waits_on_it() {
    let w = live_world("gone");
    let name = start_first(&w);
    set_ctr(&w, &name, "status", "gone\n");
    w.run_ok(&[]);

    let rows = explainer_rows(&w);
    assert_eq!(rows.len(), 1, "{rows:?}");
    assert!(rows[0]["status"].as_str().is_some_and(|s| s.starts_with("failed")), "{}", rows[0]);
    assert_eq!(rows[0]["explanation"], "missing", "{}", rows[0]);
    assert_eq!(rows[0]["issue"], 12, "{}", rows[0]);
    let m = markers(&w);
    assert_eq!(m.len(), 1);
    assert!(marker_published(&m[0].1), "marked published, so no pass waits: {}", m[0].1);
    let calls = lines_naming(&w, &name).len();
    w.run_ok(&[]);
    w.run_ok(&[]);

    assert_eq!(explainer_rows(&w).len(), 1, "{:?}", explainer_rows(&w));
    assert_eq!(lines_naming(&w, &name).len(), calls, "no pass looks at it again:\n{}", w.log("docker.log"));
    assert_eq!(explainer_runs(&w).len(), 1, "and none starts it again");
}

// ---- one at a time -----------------------------------------------------------------------------

#[test]
fn a_second_part_whose_lines_end_while_the_first_explainer_runs_starts_its_own_on_the_pass_after_the_first_ends() {
    let w = two_parts("one-at-a-time");
    let first = start_first(&w);
    // Part 2's lines ended in the same pass; its explainer waits.
    assert_eq!(rig_runs(&w, "key-rig-a"), 2, "part 2's seats ran: {}", w.log("docker.log"));
    w.run_ok(&[]);
    w.run_ok(&[]);
    assert_eq!(explainer_runs(&w).len(), 1, "one explainer at a time: {:?}", explainer_runs(&w));
    assert_eq!(names(&w).len(), 1);
    assert!(explainer_rows(&w).is_empty());

    play_exit(&w, &first, 0, STARTED, FINISHED, LOG_OK, true);
    w.run_ok(&[]);

    let rows = explainer_rows(&w);
    assert_eq!(rows.len(), 1, "the first part's row only: {rows:?}");
    assert_eq!(rows[0]["issue"], 12, "{}", rows[0]);
    assert_eq!(stops_naming(&w, "rm", &first), 1, "{}", w.log("docker-stop.log"));
    let runs = explainer_runs(&w);
    assert_eq!(runs.len(), 2, "the second part's explainer started on the pass after the first ended: {runs:?}");
    let n = names(&w);
    assert_ne!(n[0], n[1]);
    assert!(runs[1].split_whitespace().any(|t| t == "-d") && !runs[1].split_whitespace().any(|t| t == "--rm"), "{}", runs[1]);
    let lines = docker_lines(&w);
    let rm_at = lines.iter().position(|l| l.starts_with("rm ") && l.split_whitespace().last() == Some(first.as_str())).unwrap();
    let second_at = lines.iter().rposition(|l| l.starts_with("run ") && l.contains("key-explainer")).unwrap();
    assert!(rm_at < second_at, "the first container was removed before the second started:\n{}", lines.join("\n"));
    assert_eq!(markers(&w).len(), 2, "{:?}", markers(&w));

    // The second runs alone, and is collected in its turn.
    assert_eq!(ctr_status(&w, &n[1]), "running");
    play_exit(&w, &n[1], 0, STARTED, FINISHED, LOG_OK, true);
    w.run_ok(&[]);
    let rows = explainer_rows(&w);
    assert_eq!(rows.len(), 2, "{rows:?}");
    assert_eq!(rows[1]["issue"], 13, "{}", rows[1]);
    assert_eq!(rows[1]["part"], 2, "{}", rows[1]);
    assert_eq!(explainer_runs(&w).len(), 2);
}

// ---- the closed pass ---------------------------------------------------------------------------

#[test]
fn the_closed_pass_finishes_a_part_whose_explainer_started_and_leaves_one_that_never_started_alone() {
    let mut w = two_parts("closed");
    let first = start_first(&w);
    let a = result_of(&w, "rig-a");
    accept(&mut w, &a);
    close_issue(&w, 12);
    close_issue(&w, 13);
    play_exit(&w, &first, 0, STARTED, FINISHED, LOG_OK, true);
    w.run_ok(&[]);

    let rows = explainer_rows(&w);
    assert_eq!(rows.len(), 1, "the started explainer is finished by the closed pass: {rows:?}");
    assert_eq!(rows[0]["issue"], 12, "{}", rows[0]);
    assert_eq!(rows[0]["status"], "Finished", "{}", rows[0]);
    assert!(explanation_on_main(&w), "{:?}", main_tree(&w));
    assert_eq!(stops_naming(&w, "rm", &first), 1, "{}", w.log("docker-stop.log"));
    let m = markers(&w);
    assert_eq!(m.len(), 1, "the closed part with no explainer got no marker: {m:?}");
    assert!(marker_published(&m[0].1), "{}", m[0].1);
    assert_eq!(explainer_runs(&w).len(), 1, "the closed pass starts none: {:?}", explainer_runs(&w));
    w.run_ok(&[]);
    assert_eq!(explainer_runs(&w).len(), 1, "{:?}", explainer_runs(&w));
    assert_eq!(explainer_rows(&w).len(), 1);
}

#[test]
fn the_closed_pass_stops_a_running_explainer_past_its_wall_limit() {
    let mut w = live_world("closed-wall");
    w.explainer_limits("wall_seconds = 2");
    let env: [(&str, &str); 0] = [];
    w.run_ok(&env);
    assert_detached(&w);
    let name = names(&w).first().cloned().unwrap_or_default();
    assert!(!name.is_empty(), "{}", w.log("docker.log"));
    let a = result_of(&w, "rig-a");
    accept(&mut w, &a);
    close_issue(&w, 12);
    std::thread::sleep(Duration::from_secs(3));
    set_ctr(&w, &name, "started", &format!("{}\n", docker_time(epoch_now() - 3600.0)));
    set_ctr(&w, &name, "logs", LOG_SMALL);
    w.run_ok(&env);
    w.run_ok(&env);

    assert_eq!(stops_naming(&w, "kill", &name), 1, "{}", w.log("docker-stop.log"));
    let rows = explainer_rows(&w);
    assert_eq!(rows.len(), 1, "{rows:?}");
    assert_eq!(rows[0]["status"], "WallClock", "{}", rows[0]);
}

// ---- STOP --------------------------------------------------------------------------------------

#[test]
fn a_pass_with_stop_set_advances_a_running_explainer_and_starts_none() {
    let w = two_parts("stop");
    let first = start_first(&w);
    let seats = docker_lines(&w).iter().filter(|l| l.starts_with("run ")).count();
    fs::write(w.af.join("STOP"), "stopped\n").unwrap();

    // While it runs: looked at, not stopped, nothing started.
    set_ctr(&w, &first, "logs", LOG_SMALL);
    w.run_ok(&[]);
    assert!(explainer_rows(&w).is_empty());
    assert_eq!(stops_naming(&w, "kill", &first), 0);
    assert_eq!(ctr_status(&w, &first), "running");

    // Once it has ended: advanced, and the second part's explainer not started.
    play_exit(&w, &first, 0, STARTED, FINISHED, LOG_OK, true);
    w.run_ok(&[]);
    let rows = explainer_rows(&w);
    assert_eq!(rows.len(), 1, "STOP still collects the running explainer: {rows:?}");
    assert_eq!(rows[0]["issue"], 12, "{}", rows[0]);
    assert!(explanation_on_main(&w), "and publishes it");
    assert_eq!(stops_naming(&w, "rm", &first), 1, "{}", w.log("docker-stop.log"));
    assert!(marker_published(&markers(&w)[0].1));
    assert_eq!(explainer_runs(&w).len(), 1, "STOP starts none: {:?}", explainer_runs(&w));
    assert_eq!(docker_lines(&w).iter().filter(|l| l.starts_with("run ")).count(), seats, "no seat started either");

    // With STOP gone the second part's explainer starts.
    fs::remove_file(w.af.join("STOP")).unwrap();
    w.run_ok(&[]);
    assert_eq!(explainer_runs(&w).len(), 2, "{:?}", explainer_runs(&w));
}

#[test]
fn a_pass_with_stop_set_stops_an_explainer_past_its_token_budget() {
    let w = live_world("stop-tokens");
    w.explainer_limits("tokens = 100");
    let env: [(&str, &str); 0] = [];
    w.run_ok(&env);
    assert_detached(&w);
    let name = names(&w).first().cloned().unwrap_or_default();
    assert!(!name.is_empty(), "{}", w.log("docker.log"));
    fs::write(w.af.join("STOP"), "stopped\n").unwrap();
    set_ctr(&w, &name, "logs", LOG_BIG);
    w.run_ok(&env);
    w.run_ok(&env);

    assert_eq!(stops_naming(&w, "kill", &name), 1, "{}", w.log("docker-stop.log"));
    let rows = explainer_rows(&w);
    assert_eq!(rows.len(), 1, "{rows:?}");
    assert_eq!(rows[0]["status"], "TokenBudget", "{}", rows[0]);
}

// ---- a restart ---------------------------------------------------------------------------------

#[test]
fn a_controller_restarted_between_passes_finds_the_container_by_the_name_in_the_marker() {
    let w = live_world("restart");
    let name = start_first(&w);
    let m = markers(&w);
    assert!(m[0].1.contains(&name), "the marker names the container: {}", m[0].1);
    // Each pass is a new process; a second's wait puts the clock past the name's timestamp.
    std::thread::sleep(Duration::from_millis(1200));
    w.run_ok(&[]);
    play_exit(&w, &name, 0, STARTED, FINISHED, LOG_OK, true);
    std::thread::sleep(Duration::from_millis(1200));
    w.run_ok(&[]);

    let calls = lines_naming(&w, &name);
    assert!(calls.iter().any(|l| l.starts_with("inspect ")), "{calls:?}");
    assert!(calls.iter().any(|l| l.starts_with("logs ")), "{calls:?}");
    assert_eq!(stops_naming(&w, "rm", &name), 1);
    assert_eq!(explainer_runs(&w).len(), 1, "never started again: {:?}", explainer_runs(&w));
    assert_eq!(explainer_rows(&w).len(), 1);
    assert!(marker_published(&markers(&w)[0].1));
}
