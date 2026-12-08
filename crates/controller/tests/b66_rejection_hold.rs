//! Acceptance tests for B-66, controller side (docs/plan.md#controller): a rejection holds the
//! part while its lines keep running, writes one `factory-feedback v1` comment, restarts every
//! idle line with it, lets a running line finish blind and then restart, and ends when the
//! validator's recheck has ended and two lines agree inside the new bounds. An agreed answer is
//! one result comment naming its lines.
//!
//! The harness is B-59's with four rigs (rig-a and rig-b share a model, rig-c and rig-d share
//! one) and these additions. The fakes append `START <proxy key>`, `END <proxy key>`,
//! `COMMENT <rig>` (a result comment), `FEEDBACK` (a `factory-feedback v1` comment) and
//! `VERDICT <word>` to `$F/events`. The fake `docker` keeps each container's prompt in
//! `$F/prompts/<proxy key>.<n>`, `<n>` being that key's n-th start. A fake hasami runs inside the
//! test as a thread: it answers each new result comment from Scott with a verdict by the answer
//! (`hasami(&world, &[("42", "too-high")])`) and leaves every other answer pending at the gate.
//! The tests read results and feedback as raw text, so they depend on no Rust type that B-66 may
//! change.
//!
//! Interfaces fixed here:
//!
//! * The single result comment. An agreed answer is one `factory-result v1` comment. Its `rig:` is
//!   the line that printed the answer first (its `branch:` and `commit:` are that line's, and the
//!   gate merges that branch), and a new optional field `rigs:` follows `rig:` and lists every
//!   line that agreed when the comment was written, in the order they printed the answer, as
//!   rig names separated by `, `, each once and `rig:` among them. The comment is written when the
//!   second line prints the answer inside the bounds, as in B-59. A line that prints the answer
//!   later adds no comment: its crate is pushed and its row written. A comment without `rigs:`
//!   (an old comment, or a rerun's lone line) names the one line `rig:`. A rerun's lone line is
//!   commented without `rigs:`.
//! * The `factory-feedback v1` comment, written from Scott's account as a `key: value` block of
//!   these fields, once each, in this order, with nothing after the block:
//!     `round`    the number of the rejection on the part, 1 for the first;
//!     `rejected` the rejected answer;
//!     `result`   AoC's word for it: `too-high`, `too-low` or `wrong`;
//!     `low`      the bounds after it: the largest answer AoC called too low (the answer must be
//!                above it), or `none`;
//!     `high`     the smallest answer AoC called too high (the answer must be below it), or `none`;
//!     `wrong`    the answers AoC called wrong with no direction, separated by `, `, or `none`;
//!     `lines`    the lines that printed the rejected answer, from the rejected result comment's
//!                `rigs:` (or its `rig:`), separated by `, `;
//!     `time`     when the controller wrote it, UTC, as `YYYY-MM-DDTHH:MM:SSZ`.
//!   One comment is written for each rejection, however many passes read the thread. Every later
//!   solver prompt carries the newest one's rejected answer and word.
//! * The row field. Every row on `records/puzzle.jsonl`, the validator's and each solver's, has
//!   `"round"`: the number of the newest `factory-feedback v1` comment on the issue when the run
//!   started, 0 before any rejection. A blind run that ends after a rejection keeps its start's
//!   round.
//!
//! A note for the solver on the type: about thirty existing tests build `ResultComment` with a
//! struct literal, and none may change, so the struct keeps its fields as they are. Carry `rigs`
//! in a new type or parse path, not as a new field of `ResultComment`. These tests read and write
//! raw comment text and fit either way.
//!
//! A part is held once a rejection (a verdict `too-high`, `too-low` or `wrong`) is on its
//! thread. A line is idle when no run of it is going.

#![allow(dead_code)]

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use factory_core::{PuzzleIssue, RigConfig, SCOTT_ACCOUNT, Verdict};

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
  author=${FAKE_AUTHOR:-scottrfrancis}
  while ! mkdir $F/lock.d 2>/dev/null; do sleep 0.02; done
  if [ "$author" = scottrfrancis ]; then
    case "$text" in
      "factory-feedback v1"*) echo "FEEDBACK" >> $F/events;;
      *) echo "COMMENT $(printf '%s' "$text" | sed -n 's/^rig: //p' | head -1)" >> $F/events;;
    esac
  else
    echo "VERDICT $(printf '%s' "$text" | sed -n 's/^result: //p' | head -1)" >> $F/events
  fi
  id=$(( $(wc -l < $d/flat) + 1 ))
  esc=$(printf '%s' "$text" | sed -e 's/\\/\\\\/g' -e 's/"/\\"/g' -e 's/\t/\\t/g' | awk 'NR>1{printf "%s", "\\n"} {printf "%s", $0}')
  printf '%s' "$text" > $d/raw.$id
  echo $author > $d/author.$id
  printf '{"id":%s,"author":"%s","body":"%s"}\n' "$id" "$author" "$esc" >> $d/flat
  printf '{"id":%s,"author":{"login":"%s"},"user":{"login":"%s"},"body":"%s"}\n' "$id" "$author" "$author" "$esc" >> $d/nest
  rmdir $F/lock.d
}
# With $F/lag-feedback the comment list leaves out the newest feedback comment, as GitHub's list
# can lag behind a comment just posted.
lagged() {
  k=
  [ -f $F/lag-feedback ] && k=$(grep -n '"body":"factory-feedback v1' "$1" | tail -1 | cut -d: -f1)
  if [ -n "$k" ]; then awk -v k="$k" 'NR != k' "$1"; else cat "$1"; fi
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
      if [ "$jq" = 1 ]; then lagged $G/$r/$num/flat
      else printf '[%s]\n' "$(lagged $G/$r/$num/nest | paste -sd, -)"; fi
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
case "$key" in key-validator) role=validator;; *) role=solver;; esac
echo "RIG $key $role" >> $F/rigs.log
nrun=$(grep -c "^RIG $key " $F/rigs.log)
cat > $F/prompts/$key.$nrun
echo "START $key" >> $F/events
if [ -f "$F/delay.$key.$nrun" ]; then sleep $(cat "$F/delay.$key.$nrun")
elif [ -f "$F/delay.$key" ]; then sleep $(cat "$F/delay.$key"); fi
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
  cp "$F/plan.default" "$ws/PLAN.md"
  printf 'target/\n' > "$ws/.gitignore"
  sol="$ws/solution.sh"
  { echo '#!/bin/sh'; echo '[ -n "$FAKE_IN_DOCKER" ] || echo host >> __F__/host-ran'; } > "$sol"
  if [ -f "$F/sol.$key.$nrun" ]; then cat "$F/sol.$key.$nrun" >> "$sol"
  elif [ -f "$F/sol.$key" ]; then cat "$F/sol.$key" >> "$sol"
  else echo 'read n < input.txt; echo $((n * 2))' >> "$sol"; fi
  chmod +x "$sol"
fi
touch "$F/done.$key"
printf '%s\n' '{"type":"result","subtype":"success"}'
echo "END $key" >> $F/events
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
        let root = std::env::temp_dir().join(format!("b66-{}-{}-{name}", std::process::id(), N.fetch_add(1, Ordering::SeqCst)));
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
        let rigs_toml = FOUR_RIGS.to_string();
        fs::write(af.join("config/rigs.toml"), &rigs_toml).unwrap();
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
        self.comments_on(12)
    }

    /// Every comment on one data issue, oldest first, as (author, body).
    fn comments_on(&self, issue: u64) -> Vec<(String, String)> {
        let d = self.issue_dir(DATA, issue);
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

const DEFAULT_PLAN: &str = "---\nprinciple: doubling\ncategory: number theory\ncues:\n  - \"Double the number\"\n---\n\n# Plan\n\n## Reasoning\n\nThe text says double.\n\n## Decisions\n\n### D1: chose u64\n\nWhy: the input is small.\n\n### D2: no table\n\nSet aside: a lookup table.\n\n## Self-test\n\nAll tests ran.\n";

/// These tests script four rigs, so they carry their own rig list and run the controller from
/// the world's AF_HOME, where it finds this list. A rig added to config/rigs.toml changes nothing.
const FOUR_RIGS: &str = "{
  rigs = {
    rig-a = { harness = \"claude-code\", model = \"claude-opus-5-5\", provider = \"anthropic\" },
    rig-b = { harness = \"pi\", model = \"claude-opus-5-5\", provider = \"anthropic\" },
    rig-c = { harness = \"pi\", model = \"coder\", provider = \"litellm\" },
    rig-d = { harness = \"pi\", model = \"coder\", provider = \"litellm\" },
  },
}
";

fn rig_names() -> Vec<String> {
    RigConfig::parse(FOUR_RIGS).unwrap().rigs.into_iter().map(|r| r.name).collect()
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


fn validator_runs(w: &World) -> usize {
    rig_starts(w).iter().filter(|k| *k == "key-validator").count()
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
    // A rig that ran twice has a row on each run's branch: the newest run's row wins.
    committed_rows(w)
        .into_iter()
        .filter(|r| r["rig"] == rig && r["role"] == "solver")
        .max_by_key(|r| r["run"].as_u64().unwrap_or(0))
        .unwrap_or_else(|| panic!("no committed row for {rig}"))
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


fn issue_with(w: &mut World, number: u64, part: u8, labels: &str) {
    let body = PuzzleIssue {
        day: 5,
        part,
        input: "2026/day-05/input.txt".into(),
        url: "https://adventofcode.com/2026/day/5".into(),
        text: PUZZLE_TEXT.into(),
    }
    .render();
    w.add_issue(DATA, number, HASAMI, "OPEN", labels, &format!("Day 5, part {part}"), &body);
}

/// The mode of every row on `$AF_HOME/records/puzzle.jsonl`.
fn modes(w: &World) -> Vec<String> {
    puzzle_rows(w).iter().map(|v| v["mode"].as_str().expect("a row has a mode").to_string()).collect()
}

// ---- B-56 ---------------------------------------------------------------------------------------

const GOOD_SUITE: [(&str, &str, &str); 2] = [("01", "4\n", "8\n"), ("02", "10\n", "20\n")];
const BAD_SUITE: [(&str, &str, &str); 1] = [("01", "4\n", "9\n")];

/// Seeds the suite of an earlier run of day 5 part `part`, issue `n`, with its marker.
fn earlier_suite(w: &World, part: u8, n: u64, pairs: &[(&str, &str, &str)]) {
    let d = w.af.join("suites").join(format!("day-05-part-{part}-i{n}"));
    fs::create_dir_all(&d).unwrap();
    for (name, input, expected) in pairs {
        fs::write(d.join(format!("{name}.input")), input).unwrap();
        fs::write(d.join(format!("{name}.expected")), expected).unwrap();
    }
    fs::write(d.join(".validated"), "").unwrap();
}

/// A world with the rerun of part 1 as issue 12, naming `rigs`, and the earlier suites: the good
/// one from issue 9 and decoys that must not be taken.
fn rerun_world(name: &str, rigs: &[&str]) -> World {
    let mut w = World::new(name);
    let mut labels = String::from("puzzle day-05 part-1 rerun");
    for r in rigs {
        labels.push_str(&format!(" rig:{r}"));
    }
    issue_with(&mut w, 12, 1, &labels);
    earlier_suite(&w, 1, 3, &BAD_SUITE); // older than the newest earlier run
    earlier_suite(&w, 1, 9, &GOOD_SUITE); // the newest earlier run of this part
    earlier_suite(&w, 1, 15, &BAD_SUITE); // a later issue
    earlier_suite(&w, 2, 10, &BAD_SUITE); // another part
    w
}

// ---- B-66 helpers -----------------------------------------------------------------------------

use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::io::Write;
use std::sync::OnceLock;
use std::sync::atomic::AtomicBool;
use std::sync::Arc;
use std::thread::JoinHandle;

const RIGS: [&str; 4] = ["rig-a", "rig-b", "rig-c", "rig-d"];
const FEEDBACK_HEADER: &str = "factory-feedback v1";
const FEEDBACK_KEYS: [&str; 8] = ["round", "rejected", "result", "low", "high", "wrong", "lines", "time"];

fn delay_run(w: &World, key: &str, n: u32, seconds: u64) {
    fs::write(w.fake.join(format!("delay.{key}.{n}")), format!("{seconds}\n")).unwrap();
}

/// What the rig's n-th container start does.
fn behave_run(w: &World, rig: &str, n: u32, body: &str) {
    fs::write(w.fake.join(format!("sol.key-{rig}.{n}")), format!("{body}\n")).unwrap();
}

fn delay(w: &World, key: &str, seconds: u64) {
    fs::write(w.fake.join(format!("delay.{key}")), format!("{seconds}\n")).unwrap();
}

fn assert_consensus_row(w: &World, rig: &str) {
    let row = committed_row_of(w, rig);
    assert_eq!(row["gate_path"], "consensus", "{rig}: {row}");
}

fn say(w: &World, rig: &str, n: u32, answer: &str) {
    behave_run(w, rig, n, &format!("echo {answer}"));
}

fn events(w: &World) -> Vec<String> {
    w.log("events").lines().map(|l| l.to_string()).collect()
}

fn positions(ev: &[String], line: &str) -> Vec<usize> {
    ev.iter().enumerate().filter(|(_, e)| *e == line).map(|(i, _)| i).collect()
}

fn nth(ev: &[String], line: &str, n: usize) -> usize {
    *positions(ev, line).get(n).unwrap_or_else(|| panic!("no event {line:?} number {n} in {ev:?}"))
}

/// The `n`th event among any of `lines`, in event order: an agreed answer is one comment, whose
/// `rig:` is whichever named line printed first (hand edit after the B-66 solver's report).
fn nth_any(ev: &[String], lines: &[&str], n: usize) -> usize {
    let mut all: Vec<usize> = lines.iter().flat_map(|l| positions(ev, l)).collect();
    all.sort_unstable();
    *all.get(n).unwrap_or_else(|| panic!("no event among {lines:?} number {n} in {ev:?}"))
}

fn count(ev: &[String], line: &str) -> usize {
    positions(ev, line).len()
}

fn next_second() {
    std::thread::sleep(Duration::from_millis(1100));
}

fn epoch_now() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs() as i64
}

fn field<'a>(raw: &'a str, key: &str) -> Option<&'a str> {
    let prefix = format!("{key}: ");
    raw.lines().find_map(|l| l.strip_prefix(prefix.as_str()))
}

/// A result comment of the program, as raw text and its fields.
#[derive(Debug, Clone)]
struct Res {
    rig: String,
    /// The lines the comment names: `rigs:` when present, else `rig:` alone.
    lines: Vec<String>,
    has_rigs_field: bool,
    branch: String,
    answer: String,
    raw: String,
}

fn parse_result(raw: &str) -> Option<Res> {
    if !raw.starts_with("factory-result v1\n") {
        return None;
    }
    let rig = field(raw, "rig")?.to_string();
    let rigs = field(raw, "rigs");
    Some(Res {
        lines: rigs.map_or_else(|| vec![rig.clone()], |l| l.split(", ").map(String::from).collect()),
        has_rigs_field: rigs.is_some(),
        rig,
        branch: field(raw, "branch")?.to_string(),
        answer: field(raw, "answer")?.to_string(),
        raw: raw.to_string(),
    })
}

fn seeded_count(w: &World) -> usize {
    w.seeded.iter().find(|s| s.0 == DATA && s.1 == 12).map_or(0, |s| s.2)
}

/// Every comment the program posted on issue 12 from Scott's account, oldest first.
fn posted(w: &World) -> Vec<String> {
    w.comments()
        .into_iter()
        .skip(seeded_count(w))
        .filter(|(a, _)| a == SCOTT_ACCOUNT)
        .map(|(_, b)| b)
        .collect()
}

/// The result comments the program posted, oldest first.
fn results(w: &World) -> Vec<Res> {
    posted(w).iter().filter_map(|b| parse_result(b)).collect()
}

/// The `factory-feedback v1` comments on the issue, oldest first, whoever wrote them.
fn feedbacks(w: &World) -> Vec<String> {
    w.comments().into_iter().filter(|(_, b)| b.starts_with(FEEDBACK_HEADER)).map(|(_, b)| b).collect()
}

fn sorted(v: &[String]) -> Vec<String> {
    let mut v = v.to_vec();
    v.sort();
    v
}

fn strs(v: &[&str]) -> Vec<String> {
    v.iter().map(|s| s.to_string()).collect()
}

fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let mp = (m + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146097 + doe - 719468
}

/// Seconds since the epoch of `YYYY-MM-DDTHH:MM:SSZ`, or `None` for any other text.
fn epoch_of(s: &str) -> Option<i64> {
    let b = s.as_bytes();
    let shape = b.len() == 20
        && b[4] == b'-' && b[7] == b'-' && b[10] == b'T' && b[13] == b':' && b[16] == b':' && b[19] == b'Z';
    if !shape {
        return None;
    }
    let n = |r: std::ops::Range<usize>| s[r].parse::<i64>().ok();
    Some(
        days_from_civil(n(0..4)?, n(5..7)?, n(8..10)?) * 86400 + n(11..13)? * 3600 + n(14..16)? * 60 + n(17..19)?,
    )
}

/// What a feedback comment must say.
struct Want<'a> {
    round: u32,
    rejected: &'a str,
    result: &'a str,
    low: &'a str,
    high: &'a str,
    wrong: &'a str,
    lines: &'a str,
}

/// Checks the format field by field: the header, the eight fields once each in order, every value,
/// the time within `[from, now + 5]`, and nothing after the block.
fn assert_feedback(body: &str, want: &Want, from: i64) {
    let mut lines = body.lines();
    assert_eq!(lines.next(), Some(FEEDBACK_HEADER), "header: {body:?}");
    let pairs: Vec<(String, String)> = lines
        .map(|l| {
            let (k, v) = l.split_once(": ").unwrap_or_else(|| panic!("a line that is not `key: value`: {l:?} in {body:?}"));
            (k.to_string(), v.to_string())
        })
        .collect();
    let keys: Vec<&str> = pairs.iter().map(|(k, _)| k.as_str()).collect();
    assert_eq!(keys, FEEDBACK_KEYS, "the fields, once each, in order: {body:?}");
    assert!(!body.contains("\n\n") && !body.trim_end().ends_with('\n'), "nothing after the block: {body:?}");
    let get = |k: &str| pairs.iter().find(|(key, _)| key == k).map(|(_, v)| v.as_str()).unwrap();
    assert_eq!(get("round"), want.round.to_string(), "{body:?}");
    assert_eq!(get("rejected"), want.rejected, "{body:?}");
    assert_eq!(get("result"), want.result, "{body:?}");
    assert_eq!(get("low"), want.low, "{body:?}");
    assert_eq!(get("high"), want.high, "{body:?}");
    assert_eq!(get("wrong"), want.wrong, "{body:?}");
    assert_eq!(get("lines"), want.lines, "{body:?}");
    let at = epoch_of(get("time")).unwrap_or_else(|| panic!("time is YYYY-MM-DDTHH:MM:SSZ: {body:?}"));
    assert!((from - 5..=epoch_now() + 5).contains(&at), "time {at} is when the comment was written: {body:?}");
}

/// A result comment in the old format, as the factory wrote one line's answer before B-66.
fn seed_result(w: &mut World, rig: &str, answer: &str) {
    let raw = format!(
        "factory-result v1\nkind: puzzle\npart: 1\nrig: {rig}\nbranch: solve/day-05-{rig}\nbase: {H40}\ncommit: {H40B}\nanswer: {answer}"
    );
    w.add_comment(DATA, 12, SCOTT_ACCOUNT, &raw);
}

/// A seeded rejection: rig-c's result on `answer`, then hasami's verdict `word` on it.
fn seed_rejection(w: &mut World, answer: &str, word: &str) {
    seed_result(w, "rig-c", answer);
    let v = Verdict { commit: H40B.into(), answer: Some(answer.into()), result: word.into(), wait_seconds: None };
    w.add_comment(DATA, 12, HASAMI, &v.render());
}

fn prompt(w: &World, key: &str, n: usize) -> String {
    fs::read_to_string(w.fake.join(format!("prompts/key-{key}.{n}")))
        .unwrap_or_else(|_| panic!("no prompt of start {n} of key-{key}: starts are {:?}", rig_starts(w)))
}

fn starts_of(w: &World, key: &str) -> usize {
    rig_starts(w).iter().filter(|k| *k == &format!("key-{key}")).count()
}

/// The fake hasami: answers each new result comment from Scott whose answer is in `rules` with
/// that verdict word, as the gate would post it, and leaves the others pending.
struct Hasami {
    stop: Arc<AtomicBool>,
    handle: Option<JoinHandle<()>>,
}

impl Drop for Hasami {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(h) = self.handle.take() {
            let _ = h.join();
        }
    }
}

fn hasami(w: &World, rules: &[(&str, &str)]) -> Hasami {
    let dir = w.issue_dir(DATA, 12);
    let gh = w.fake.join("bin/gh");
    let rules: Vec<(String, String)> = rules.iter().map(|(a, r)| (a.to_string(), r.to_string())).collect();
    let stop = Arc::new(AtomicBool::new(false));
    let flag = stop.clone();
    let handle = std::thread::spawn(move || {
        let mut done: HashSet<String> = HashSet::new();
        while !flag.load(Ordering::SeqCst) {
            let n = fs::read_to_string(dir.join("flat")).unwrap_or_default().lines().count();
            let mut pending = Vec::new();
            for i in 1..=n {
                let author = fs::read_to_string(dir.join(format!("author.{i}"))).unwrap_or_default();
                let raw = fs::read_to_string(dir.join(format!("raw.{i}"))).unwrap_or_default();
                if author.trim() == HASAMI {
                    if let Some(c) = field(&raw, "commit") {
                        done.insert(c.to_string());
                    }
                } else if author.trim() == SCOTT_ACCOUNT && raw.starts_with("factory-result v1\n") {
                    pending.push(raw);
                }
            }
            for raw in pending {
                let (Some(commit), Some(answer)) = (field(&raw, "commit"), field(&raw, "answer")) else { continue };
                if done.contains(commit) {
                    continue;
                }
                let Some((_, word)) = rules.iter().find(|(a, _)| a == answer) else { continue };
                let v = Verdict { commit: commit.into(), answer: Some(answer.into()), result: word.clone(), wait_seconds: None };
                let mut child = Command::new(&gh)
                    .env("FAKE_AUTHOR", HASAMI)
                    .args(["issue", "comment", "12", "--repo", DATA, "--body-file", "-"])
                    .stdin(Stdio::piped())
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .spawn()
                    .expect("the fake gh runs");
                child.stdin.take().unwrap().write_all(v.render().as_bytes()).unwrap();
                let _ = child.wait();
                done.insert(commit.to_string());
            }
            std::thread::sleep(Duration::from_millis(50));
        }
    });
    Hasami { stop, handle: Some(handle) }
}

/// A scenario that ran once: the world it left, whether the pass succeeded, and when it began.
struct Ran {
    w: World,
    ok: bool,
    detail: String,
    t0: i64,
}

impl Ran {
    fn ok(&self) -> &World {
        assert!(self.ok, "the controller pass failed: {}", self.detail);
        &self.w
    }
}

fn run_scenario(w: World, rules: &[(&str, &str)]) -> Ran {
    let t0 = epoch_now();
    let h = hasami(&w, rules);
    let out = w.run(&[]);
    drop(h);
    let detail = format!(
        "{:?}\nstderr: {}\nlog: {}",
        out.status,
        String::from_utf8_lossy(&out.stderr),
        fs::read_to_string(w.af.join("logs/controller.log")).unwrap_or_default()
    );
    Ran { ok: out.status.success(), detail, w, t0 }
}

/// The round of every run on `records/puzzle.jsonl`, by (role, rig, run). A run's rows agree.
fn rounds(w: &World) -> BTreeMap<(String, String, u64), u64> {
    let mut seen: BTreeMap<(String, String, u64), BTreeSet<u64>> = BTreeMap::new();
    for row in puzzle_rows(w) {
        let role = row["role"].as_str().unwrap_or_default().to_string();
        let rig = if role == "validator" { String::new() } else { row["rig"].as_str().unwrap_or_default().to_string() };
        let run = row["run"].as_u64().unwrap_or(0);
        let round = row["round"].as_u64().unwrap_or_else(|| panic!("a row without a numeric `round`: {row}"));
        seen.entry((role, rig, run)).or_default().insert(round);
    }
    seen.into_iter()
        .map(|(k, v)| {
            assert_eq!(v.len(), 1, "the rows of one run name one round: {k:?} {v:?}");
            (k, v.into_iter().next().unwrap())
        })
        .collect()
}

fn round_of(r: &BTreeMap<(String, String, u64), u64>, rig: &str, run: u64) -> u64 {
    let key = if rig == "validator" { ("validator".to_string(), String::new(), run) } else { ("solver".to_string(), rig.to_string(), run) };
    *r.get(&key).unwrap_or_else(|| panic!("no row for {rig} run {run} in {r:?}"))
}

/// Every run of one key starts only after the run before it ended.
fn assert_never_two_at_once(ev: &[String], key: &str) {
    let seq: Vec<&str> = ev
        .iter()
        .filter(|e| *e == &format!("START {key}") || *e == &format!("END {key}"))
        .map(|e| e.split(' ').next().unwrap())
        .collect();
    for (i, e) in seq.iter().enumerate() {
        assert_eq!(*e, if i % 2 == 0 { "START" } else { "END" }, "{key} ran twice at once: {seq:?}");
    }
}

// ---- one agreed answer, one comment -------------------------------------------------------------

#[test]
fn an_agreed_answer_is_one_result_comment_naming_its_lines() {
    let mut w = World::new("one-comment");
    live_issue(&mut w);
    behave(&w, "rig-a", DOUBLE);
    behave(&w, "rig-b", DOUBLE);
    delay(&w, "key-rig-b", 2);
    constant(&w, "rig-c", "9");
    constant(&w, "rig-d", "8");
    w.run_ok(&[]);

    let r = results(&w);
    assert_eq!(r.len(), 1, "one comment for the answer two lines printed: {:?}\n{}", posted(&w), w.log("controller.log"));
    assert_eq!(r[0].answer, "42");
    assert_eq!(r[0].rig, "rig-a", "rig is the line that printed it first: {}", r[0].raw);
    assert!(r[0].has_rigs_field, "the comment names its lines with `rigs:`: {}", r[0].raw);
    assert_eq!(r[0].lines, ["rig-a", "rig-b"], "{}", r[0].raw);
    assert!(r[0].raw.contains("\nrigs: rig-a, rig-b\n"), "{}", r[0].raw);
    assert!(r[0].branch.contains("rig-a"), "the branch is the first line's: {}", r[0].raw);
    // Both lines' crates are pushed and both rows say consensus.
    for rig in ["rig-a", "rig-b"] {
        assert_consensus_row(&w, rig);
        assert!(!branches_holding(&w, &crate_path("2026", rig)).is_empty(), "{rig}'s crate is on its branch");
    }
}

#[test]
fn a_line_that_prints_the_agreed_answer_after_the_comment_adds_no_second_comment() {
    let mut w = World::new("late-third");
    live_issue(&mut w);
    behave(&w, "rig-a", DOUBLE);
    behave(&w, "rig-b", DOUBLE);
    behave(&w, "rig-c", DOUBLE);
    delay(&w, "key-rig-b", 2);
    delay(&w, "key-rig-c", 7);
    constant(&w, "rig-d", "8");
    w.run_ok(&[]);

    let r = results(&w);
    assert_eq!(r.len(), 1, "the answer is commented once: {:?}", posted(&w));
    assert_eq!(r[0].lines, ["rig-a", "rig-b"], "{}", r[0].raw);
    let ev = events(&w);
    assert!(nth(&ev, "COMMENT rig-a", 0) < nth(&ev, "END key-rig-c", 0), "commented before the third line ends: {ev:?}");
    assert!(!branches_holding(&w, &crate_path("2026", "rig-c")).is_empty(), "rig-c's crate is pushed");
    assert_eq!(committed_row_of(&w, "rig-c")["answer"], "42", "and its row written");
}

// ---- a seeded rejection: the feedback comment, every idle line, the rows -------------------------

/// The pass on a thread that already holds a rejection of 42 by rig-c, with the validator slow and
/// rig-a and rig-b agreeing on 30. Every line is idle, so every line starts with the feedback.
fn seeded() -> &'static Ran {
    static S: OnceLock<Ran> = OnceLock::new();
    S.get_or_init(|| {
        let mut w = World::new("seeded");
        live_issue(&mut w);
        seed_rejection(&mut w, "42", "too-high");
        constant(&w, "rig-a", "30");
        constant(&w, "rig-b", "30");
        constant(&w, "rig-c", "42");
        constant(&w, "rig-d", "9");
        delay_run(&w, "key-validator", 1, 5);
        let mut ran = run_scenario(w, &[]);
        if ran.ok {
            next_second();
            let out = ran.w.run(&[]);
            ran.ok = out.status.success();
        }
        ran
    })
}

#[test]
fn a_rejection_writes_one_feedback_comment_with_every_field() {
    let r = seeded();
    let w = r.ok();
    let fb = feedbacks(w);
    assert_eq!(fb.len(), 1, "one comment for the one rejection, though two passes read it: {fb:?}\n{}", w.log("controller.log"));
    assert_feedback(&fb[0], &Want { round: 1, rejected: "42", result: "too-high", low: "none", high: "42", wrong: "none", lines: "rig-c" }, r.t0);
    assert_eq!(w.comments().iter().filter(|(a, b)| b.starts_with(FEEDBACK_HEADER) && a == SCOTT_ACCOUNT).count(), 1, "from Scott's account");
}

#[test]
fn the_feedback_comment_carries_the_bounds_after_each_kind_of_rejection() {
    for (word, low, high, wrong) in [("too-low", "42", "none", "none"), ("wrong", "none", "none", "42")] {
        let mut w = World::new("feedback-words");
        live_issue(&mut w);
        seed_rejection(&mut w, "42", word);
        let t0 = epoch_now();
        w.run_ok(&[]);
        let fb = feedbacks(&w);
        assert_eq!(fb.len(), 1, "{word}: {fb:?}\n{}", w.log("controller.log"));
        assert_feedback(&fb[0], &Want { round: 1, rejected: "42", result: word, low, high, wrong, lines: "rig-c" }, t0);
    }
}

#[test]
fn every_idle_line_starts_with_the_feedback_in_its_prompt_whether_or_not_its_answer_is_ruled_out() {
    let w = seeded().ok();
    let ev = events(w);
    assert_eq!(count(&ev, "FEEDBACK"), 1, "{ev:?}");
    let feedback = nth(&ev, "FEEDBACK", 0);
    for rig in RIGS {
        assert_eq!(starts_of(w, rig), 1, "{rig} starts once on the held part: {:?}", rig_starts(w));
        assert!(feedback < nth(&ev, &format!("START key-{rig}"), 0), "{rig} starts after the feedback is written: {ev:?}");
        let p = prompt(w, rig, 1);
        assert!(p.contains("42") && p.contains("too-high"), "{rig}'s prompt carries the rejected answer and AoC's word: {p}");
    }
}

#[test]
fn every_row_of_a_held_part_records_its_round() {
    let w = seeded().ok();
    let r = rounds(w);
    assert_eq!(round_of(&r, "validator", 1), 1, "{r:?}");
    for rig in RIGS {
        assert_eq!(round_of(&r, rig, 1), 1, "{rig}: {r:?}");
    }
    assert!(r.values().all(|n| *n == 1), "{r:?}");
}

#[test]
fn the_hold_ends_when_the_recheck_has_ended_and_two_lines_agree_inside_the_bounds() {
    let w = seeded().ok();
    let r = results(w);
    assert_eq!(r.len(), 1, "one comment for the answer rig-a and rig-b printed: {:?}\n{}", posted(w), w.log("controller.log"));
    assert_eq!(r[0].answer, "30", "42 is out of the bounds: {}", r[0].raw);
    assert_eq!(sorted(&r[0].lines), ["rig-a", "rig-b"], "{}", r[0].raw);
    let ev = events(w);
    assert!(nth_any(&ev, &["COMMENT rig-a", "COMMENT rig-b"], 0) > nth(&ev, "END key-validator", 0), "not before the recheck ended: {ev:?}");
    assert!(nth(&ev, "FEEDBACK", 0) < nth(&ev, "START key-rig-a", 0), "the feedback is written before any line starts: {ev:?}");
}

#[test]
fn a_hold_writes_no_stop() {
    let r = seeded();
    let w = r.ok();
    assert!(!feedbacks(w).is_empty(), "the part was held");
    assert!(!w.af.join("STOP").exists(), "a hold never sets STOP: {}", w.log("controller.log"));
}

// ---- a rejection while lines run ---------------------------------------------------------------

/// rig-a and rig-b print 42 and agree (rig-b two seconds later), hasami rejects 42 as too high,
/// and the controller restarts the lines. rig-c ended at once with 9, so it is idle at the
/// rejection and its answer is not ruled out; rig-d runs 12 seconds and prints 30 blind.
/// In round 1 rig-c prints 30, so rig-d's blind 30 agrees with it when its seat ends.
fn hold() -> &'static Ran {
    static S: OnceLock<Ran> = OnceLock::new();
    S.get_or_init(|| {
        let mut w = World::new("hold");
        live_issue(&mut w);
        say(&w, "rig-a", 1, "42");
        say(&w, "rig-b", 1, "42");
        delay_run(&w, "key-rig-b", 1, 2);
        say(&w, "rig-c", 1, "9");
        say(&w, "rig-d", 1, "30");
        delay_run(&w, "key-rig-d", 1, 12);
        say(&w, "rig-a", 2, "17");
        say(&w, "rig-b", 2, "18");
        say(&w, "rig-c", 2, "30");
        say(&w, "rig-d", 2, "19");
        run_scenario(w, &[("42", "too-high")])
    })
}

#[test]
fn a_rejection_during_the_round_writes_one_feedback_naming_the_lines_that_printed_the_answer() {
    let r = hold();
    let w = r.ok();
    let fb = feedbacks(w);
    assert_eq!(fb.len(), 1, "{fb:?}\n{}", w.log("controller.log"));
    assert_feedback(&fb[0], &Want { round: 1, rejected: "42", result: "too-high", low: "none", high: "42", wrong: "none", lines: "rig-a, rig-b" }, r.t0);
    let ev = events(w);
    assert!(nth(&ev, "VERDICT too-high", 0) < nth(&ev, "FEEDBACK", 0), "the feedback answers the verdict: {ev:?}");
}

#[test]
fn the_validator_recheck_starts_after_the_rejection() {
    let w = hold().ok();
    let ev = events(w);
    assert_eq!(count(&ev, "START key-validator"), 2, "the first check and the recheck: {ev:?}");
    assert!(nth(&ev, "VERDICT too-high", 0) < nth(&ev, "START key-validator", 1), "{ev:?}");
}

#[test]
fn every_idle_line_starts_at_once_with_the_feedback_while_another_line_still_runs_blind() {
    let w = hold().ok();
    let ev = events(w);
    let feedback = nth(&ev, "FEEDBACK", 0);
    let blind_ends = nth(&ev, "END key-rig-d", 0);
    for rig in ["rig-a", "rig-b", "rig-c"] {
        let again = nth(&ev, &format!("START key-{rig}"), 1);
        assert!(feedback < again && again < blind_ends, "{rig} restarts after the feedback and before rig-d's blind run ends: {ev:?}");
        let p = prompt(w, rig, 2);
        assert!(p.contains("42") && p.contains("too-high"), "{rig}'s second prompt carries the feedback: {p}");
        let blind = prompt(w, rig, 1);
        assert!(!blind.contains("too-high"), "{rig}'s first prompt is blind: {blind}");
    }
}

#[test]
fn a_line_whose_answer_the_rejection_does_not_rule_out_starts_with_the_feedback_too() {
    // rig-c printed 9 in round 0, and 9 is inside the bounds the rejection of 42 leaves.
    let w = hold().ok();
    let ev = events(w);
    assert!(nth(&ev, "FEEDBACK", 0) < nth(&ev, "START key-rig-c", 1), "{ev:?}");
    assert!(prompt(w, "rig-c", 2).contains("too-high"), "{}", prompt(w, "rig-c", 2));
}

#[test]
fn a_running_line_finishes_blind_and_then_starts_with_the_feedback() {
    let w = hold().ok();
    let ev = events(w);
    let blind = prompt(w, "rig-d", 1);
    assert!(!blind.contains("too-high") && !blind.contains("rejected"), "rig-d started before the rejection: {blind}");
    assert!(nth(&ev, "FEEDBACK", 0) < nth(&ev, "END key-rig-d", 0), "the rejection came while rig-d ran: {ev:?}");
    assert_eq!(starts_of(w, "rig-d"), 2, "{:?}", rig_starts(w));
    assert!(nth(&ev, "END key-rig-d", 0) < nth(&ev, "START key-rig-d", 1), "it starts again when the blind run ends: {ev:?}");
    let p = prompt(w, "rig-d", 2);
    assert!(p.contains("42") && p.contains("too-high"), "{p}");
}

#[test]
fn no_line_runs_twice_in_a_round() {
    let w = hold().ok();
    let ev = events(w);
    for rig in RIGS {
        assert_eq!(starts_of(w, rig), 2, "one blind run and one run with the feedback for {rig}: {:?}", rig_starts(w));
        assert_never_two_at_once(&ev, &format!("key-{rig}"));
    }
    assert_eq!(starts_of(w, "validator"), 2, "{:?}", rig_starts(w));
}

#[test]
fn each_row_records_its_round_and_a_blind_run_that_ends_after_the_rejection_keeps_round_0() {
    let w = hold().ok();
    let r = rounds(w);
    for rig in RIGS {
        assert_eq!(round_of(&r, rig, 1), 0, "{rig}'s first run started before the rejection: {r:?}");
        assert_eq!(round_of(&r, rig, 2), 1, "{rig}'s second run started with the feedback: {r:?}");
    }
    assert_eq!(round_of(&r, "validator", 1), 0, "{r:?}");
    assert_eq!(round_of(&r, "validator", 2), 1, "{r:?}");
}

#[test]
fn a_blind_answer_that_ends_after_the_rejection_and_agrees_with_a_round_1_answer_is_shipped() {
    let w = hold().ok();
    let r = results(w);
    assert_eq!(r.iter().map(|x| x.answer.as_str()).collect::<Vec<_>>(), ["42", "30"], "{:?}\n{}", posted(w), w.log("controller.log"));
    let shipped = &r[1];
    assert_eq!(shipped.rig, "rig-c", "rig-c printed 30 first, in round 1: {}", shipped.raw);
    assert_eq!(shipped.lines, ["rig-c", "rig-d"], "{}", shipped.raw);
    assert!(shipped.branch.ends_with("-r2"), "rig-c's round-1 run: {}", shipped.branch);
    let ev = events(w);
    let at = nth(&ev, "COMMENT rig-c", 0);
    assert!(nth(&ev, "END key-rig-d", 0) < at && at < nth(&ev, "END key-rig-d", 1), "commented when the blind seat ends, before the next run does: {ev:?}");
    let rows: Vec<_> = puzzle_rows(w).into_iter().filter(|r| r["rig"] == "rig-d" && r["run"] == 1).collect();
    assert!(rows.iter().any(|r| r["gate_path"] == "consensus" && r["answer"] == "30" && r["round"] == 0), "{rows:?}");
}

#[test]
fn a_hold_during_the_round_writes_no_stop() {
    let w = hold().ok();
    assert!(!feedbacks(w).is_empty());
    assert!(!w.af.join("STOP").exists(), "a hold never sets STOP: {}", w.log("controller.log"));
}

// ---- the recheck holds the vote ------------------------------------------------------------------

#[test]
fn two_lines_that_agree_inside_the_new_bounds_wait_for_the_validator_recheck_to_end() {
    static S: OnceLock<Ran> = OnceLock::new();
    let r = S.get_or_init(|| {
        let mut w = World::new("recheck-holds");
        live_issue(&mut w);
        say(&w, "rig-a", 1, "42");
        say(&w, "rig-b", 1, "42");
        delay_run(&w, "key-rig-b", 1, 2);
        say(&w, "rig-c", 1, "9");
        say(&w, "rig-d", 1, "8");
        say(&w, "rig-a", 2, "30");
        say(&w, "rig-b", 2, "30");
        say(&w, "rig-c", 2, "7");
        say(&w, "rig-d", 2, "6");
        delay_run(&w, "key-validator", 2, 9);
        run_scenario(w, &[("42", "too-high")])
    });
    let w = r.ok();
    assert_eq!(feedbacks(w).len(), 1, "{}", w.log("controller.log"));
    let res = results(w);
    assert_eq!(res.iter().map(|x| x.answer.as_str()).collect::<Vec<_>>(), ["42", "30"], "{:?}\n{}", posted(w), w.log("controller.log"));
    assert_eq!(sorted(&res[1].lines), ["rig-a", "rig-b"], "{}", res[1].raw);
    let ev = events(w);
    assert!(nth(&ev, "END key-rig-a", 1) < nth(&ev, "END key-validator", 1), "the lines agreed while the recheck ran: {ev:?}");
    assert!(nth_any(&ev, &["COMMENT rig-a", "COMMENT rig-b"], 1) > nth(&ev, "END key-validator", 1), "the hold ends with the recheck: {ev:?}");
}

// ---- a second rejection ----------------------------------------------------------------------------

#[test]
fn a_second_rejection_opens_round_2_with_its_own_feedback_and_a_running_line_finishes_blind_to_it() {
    static S: OnceLock<Ran> = OnceLock::new();
    let r = S.get_or_init(|| {
        let mut w = World::new("round-2");
        live_issue(&mut w);
        say(&w, "rig-a", 1, "42");
        say(&w, "rig-b", 1, "42");
        delay_run(&w, "key-rig-b", 1, 2);
        say(&w, "rig-c", 1, "9");
        say(&w, "rig-d", 1, "8");
        say(&w, "rig-a", 2, "30");
        say(&w, "rig-b", 2, "30");
        delay_run(&w, "key-rig-b", 2, 2);
        say(&w, "rig-c", 2, "7");
        delay_run(&w, "key-rig-c", 2, 14);
        say(&w, "rig-d", 2, "6");
        say(&w, "rig-a", 3, "35");
        say(&w, "rig-b", 3, "35");
        say(&w, "rig-c", 3, "5");
        say(&w, "rig-d", 3, "4");
        run_scenario(w, &[("42", "too-high"), ("30", "too-low")])
    });
    let w = r.ok();
    let fb = feedbacks(w);
    assert_eq!(fb.len(), 2, "one comment for each rejection: {fb:?}\n{}", w.log("controller.log"));
    assert_feedback(&fb[0], &Want { round: 1, rejected: "42", result: "too-high", low: "none", high: "42", wrong: "none", lines: "rig-a, rig-b" }, r.t0);
    assert_feedback(&fb[1], &Want { round: 2, rejected: "30", result: "too-low", low: "30", high: "42", wrong: "none", lines: "rig-a, rig-b" }, r.t0);

    let ev = events(w);
    let second = nth(&ev, "FEEDBACK", 1);
    let blind_ends = nth(&ev, "END key-rig-c", 1);
    assert!(second < blind_ends, "rig-c's second run was still going at the second rejection: {ev:?}");
    for rig in ["rig-a", "rig-b", "rig-d"] {
        let third = nth(&ev, &format!("START key-{rig}"), 2);
        assert!(second < third && third < blind_ends, "{rig} starts round 2 at once: {ev:?}");
    }
    assert!(blind_ends < nth(&ev, "START key-rig-c", 2), "rig-c starts round 2 when its blind run ends: {ev:?}");
    for rig in RIGS {
        let p = prompt(w, rig, 3);
        assert!(p.contains("30") && p.contains("too-low"), "{rig}'s round-2 prompt carries the newest feedback: {p}");
        let earlier = prompt(w, rig, 2);
        assert!(earlier.contains("too-high") && !earlier.contains("too-low"), "{rig}'s round-1 prompt: {earlier}");
        assert_eq!(starts_of(w, rig), 3, "one run in each round: {:?}", rig_starts(w));
        assert_never_two_at_once(&ev, &format!("key-{rig}"));
    }
    assert_eq!(starts_of(w, "validator"), 3, "a recheck for each rejection: {:?}", rig_starts(w));

    let rd = rounds(w);
    for rig in RIGS {
        for (run, round) in [(1, 0), (2, 1), (3, 2)] {
            assert_eq!(round_of(&rd, rig, run), round, "{rig} run {run}: {rd:?}");
        }
    }
    let res = results(w);
    assert_eq!(res.iter().map(|x| x.answer.as_str()).collect::<Vec<_>>(), ["42", "30", "35"], "{:?}", posted(w));
    assert!(!w.af.join("STOP").exists(), "two rejections are no reason to stop: {}", w.log("controller.log"));
}

// ---- one run per line in a held round --------------------------------------------------------------

/// The stuck comments the controller posted.
fn stuck_comments(w: &World) -> Vec<String> {
    posted(w).into_iter().filter(|b| b.starts_with(controller::STUCK_HEADLINE)).collect()
}

/// Right on the examples, `answer` on the real input.
fn right_on_examples(answer: &str) -> String {
    format!("read n < input.txt; if [ \"$n\" = 21 ]; then echo {answer}; else echo $((n * 2)); fi")
}

/// Wrong on the examples (7), `answer` on the real input.
fn wrong_on_examples(answer: &str) -> String {
    format!("read n < input.txt; if [ \"$n\" = 21 ]; then echo {answer}; else echo 7; fi")
}

#[test]
fn a_line_whose_run_fails_the_suite_waits_for_the_next_round_before_it_runs_again() {
    let mut w = World::new("failing-waits");
    live_issue(&mut w);
    seed_rejection(&mut w, "42", "too-high");
    // Four different answers inside the bounds, each failing both examples: nothing agrees and every
    // line has failing cases to rerun with, and runs left.
    for (rig, answer) in [("rig-a", "30"), ("rig-b", "31"), ("rig-c", "32"), ("rig-d", "33")] {
        behave(&w, rig, &wrong_on_examples(answer));
    }
    for _ in 0..3 {
        w.run_ok(&[]);
        next_second();
    }
    for rig in RIGS {
        assert_eq!(starts_of(&w, rig), 1, "{rig} runs once in round 1, failing cases or not: {:?}\n{}", rig_starts(&w), w.log("controller.log"));
    }
    assert_eq!(feedbacks(&w).len(), 1);
    assert!(results(&w).is_empty(), "{:?}", posted(&w));

    // A second rejection opens round 2, and each line runs again, once.
    let raw = format!("factory-result v1\nkind: puzzle\npart: 1\nrig: rig-c\nbranch: solve/day-05-rig-c-2\nbase: {H40}\ncommit: {H40}\nanswer: 32");
    w.add_comment(DATA, 12, SCOTT_ACCOUNT, &raw);
    let v = Verdict { commit: H40.into(), answer: Some("32".into()), result: "too-low".into(), wait_seconds: None };
    w.add_comment(DATA, 12, HASAMI, &v.render());
    for _ in 0..2 {
        w.run_ok(&[]);
        next_second();
    }
    assert_eq!(feedbacks(&w).len(), 2, "{:?}", feedbacks(&w));
    for rig in RIGS {
        assert_eq!(starts_of(&w, rig), 2, "{rig} runs once more, in round 2: {:?}\n{}", rig_starts(&w), w.log("controller.log"));
        let p = prompt(&w, rig, 2);
        assert!(p.contains("too-low"), "{rig}'s round-2 prompt carries the new feedback: {p}");
    }
}

#[test]
fn a_held_round_in_which_every_line_has_run_with_no_agreement_is_commented_stuck_once() {
    let mut w = World::new("held-stuck");
    live_issue(&mut w);
    seed_rejection(&mut w, "42", "too-high");
    // Four different answers inside the bounds, each passing the suite.
    for (rig, answer) in [("rig-a", "30"), ("rig-b", "31"), ("rig-c", "32"), ("rig-d", "33")] {
        behave(&w, rig, &right_on_examples(answer));
    }
    for _ in 0..6 {
        w.run_ok(&[]);
        next_second();
        if !stuck_comments(&w).is_empty() {
            break;
        }
    }
    assert_eq!(stuck_comments(&w).len(), 1, "stuck once every line has run: {:?}\n{}", posted(&w), w.log("controller.log"));
    for _ in 0..2 {
        w.run_ok(&[]);
        next_second();
    }
    assert_eq!(stuck_comments(&w).len(), 1, "and never again: {:?}", posted(&w));
    assert!(results(&w).is_empty(), "no answer is commented: {:?}", posted(&w));
    assert_eq!(feedbacks(&w).len(), 1, "the round was held, with its one feedback: {:?}", posted(&w));
    for rig in RIGS {
        assert_eq!(starts_of(&w, rig), 1, "{rig}: {:?}", rig_starts(&w));
    }
    assert!(!w.af.join("STOP").exists());
}

// ---- the hold file (B-65) on a held part ------------------------------------------------------------

#[test]
fn a_line_the_hold_file_names_gets_no_seat_from_a_rejection_in_the_round_or_at_the_next_pass() {
    // B-65 keeps rig-d off the part. B-66 starts every idle line that has not run in the round when
    // a rejection lands, and rig-d has not run at all, so the hold file must keep it off that start
    // too, while the round runs and at the next pass.
    let mut w = World::new("hold-file");
    live_issue(&mut w);
    fs::write(w.af.join("HOLD"), "rig-d\n").unwrap();
    say(&w, "rig-a", 1, "42");
    say(&w, "rig-b", 1, "42");
    delay_run(&w, "key-rig-b", 1, 2);
    say(&w, "rig-c", 1, "9");
    say(&w, "rig-a", 2, "30");
    say(&w, "rig-b", 2, "30");
    say(&w, "rig-c", 2, "31");
    let mut ran = run_scenario(w, &[("42", "too-high")]);
    if ran.ok {
        next_second();
        ran.ok = ran.w.run(&[]).status.success();
    }
    let w = ran.ok();
    assert_eq!(feedbacks(w).len(), 1, "the part was held: {}", w.log("controller.log"));
    for rig in ["rig-a", "rig-b", "rig-c"] {
        assert_eq!(starts_of(w, rig), 2, "{rig} runs blind and then with the feedback: {:?}", rig_starts(w));
    }
    assert_eq!(starts_of(w, "rig-d"), 0, "a held line gets no seat: {:?}\n{}", rig_starts(w), w.log("controller.log"));
    assert!(puzzle_rows(w).iter().all(|r| r["rig"] != "rig-d"), "and no row");
}

// ---- the edges mutation testing found unchecked -------------------------------------------------

/// The Control Tower's metrics file after the passes so far.
fn metrics(w: &World) -> String {
    fs::read_to_string(w.af.join("status/metrics")).unwrap_or_default()
}

/// The seconds `af_stage_seconds` holds for day 5 part 1's `stage`, if any.
fn stage_seconds(m: &str, stage: &str) -> Option<f64> {
    let prefix = format!("af_stage_seconds{{item=\"day-05-part-1\",stage=\"{stage}\"}} ");
    m.lines().find_map(|l| l.strip_prefix(prefix.as_str())).and_then(|v| v.trim().parse().ok())
}

/// The round directories the controller prepared for issue 12, `work/day-05-part-1-i12-<ts>`.
fn round_dirs(w: &World) -> usize {
    fs::read_dir(w.af.join("work"))
        .map(|d| {
            d.filter_map(Result::ok)
                .filter(|e| e.file_name().to_str().and_then(|n| n.strip_prefix("day-05-part-1-i12-")).is_some_and(|ts| ts.bytes().all(|b| b.is_ascii_digit())))
                .count()
        })
        .unwrap_or(0)
}

#[test]
fn a_rerun_is_never_held_so_a_rejection_writes_no_feedback_and_each_line_is_commented_on_its_own() {
    let mut w = rerun_world("rerun-not-held", &["rig-a", "rig-b"]);
    seed_rejection(&mut w, "42", "too-high");
    // Each binary sleeps two seconds per case, so checking the two lines on the suite's two cases
    // takes at least eight seconds.
    for rig in ["rig-a", "rig-b"] {
        behave(&w, rig, &format!("sleep 2; {}", right_on_examples("30")));
    }
    w.run_ok(&[]);
    assert!(feedbacks(&w).is_empty(), "a rerun writes no feedback: {:?}\n{}", feedbacks(&w), w.log("controller.log"));
    let r = results(&w);
    assert_eq!(r.len(), 2, "each line is commented on its own: {:?}", posted(&w));
    assert!(r.iter().all(|x| !x.has_rigs_field && x.answer == "30"), "{r:?}");
    assert_eq!(sorted(&r.iter().map(|x| x.rig.clone()).collect::<Vec<_>>()), ["rig-a", "rig-b"]);
    for rig in ["rig-a", "rig-b"] {
        let p = prompt(&w, rig, 1);
        assert!(!p.contains("feedback round"), "{rig}'s prompt carries no hold feedback: {p}");
    }
    // A rerun seats no validator; its round still shows the solve and check stages, and the check
    // stage holds the time the checks took.
    let m = metrics(&w);
    assert!(stage_seconds(&m, "solve").is_some(), "{m}");
    let check = stage_seconds(&m, "check").unwrap_or_else(|| panic!("no check stage: {m}"));
    assert!(check >= 6.0, "the checks ran each binary on the suite's cases, two seconds each: check {check}\n{m}");
}

#[test]
fn the_validator_recheck_reads_the_rejected_answer() {
    let w = hold().ok();
    let recheck = prompt(w, "validator", 2);
    assert!(recheck.contains("42") && recheck.contains("too-high"), "the recheck names the rejected answer: {recheck}");
    assert!(!prompt(w, "validator", 1).contains("too-high"), "the first check came before any rejection");
}

#[test]
fn every_solver_seat_of_the_part_records_its_recipe_on_the_part() {
    let w = seeded().ok();
    let state: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(w.af.join("state/puzzle-day-05-part-1-i12.json")).unwrap()).unwrap();
    let recipes: BTreeSet<String> =
        state["recipes"].as_array().expect("recipes").iter().map(|r| r.as_str().unwrap().to_string()).collect();
    let solvers: BTreeSet<String> = puzzle_rows(w)
        .iter()
        .filter(|r| r["role"] == "solver")
        .filter_map(|r| r["recipe_sha256"].as_str().map(str::to_string))
        .collect();
    assert!(!solvers.is_empty(), "the solver rows carry their recipe");
    assert_eq!(recipes, solvers, "the part holds the solver seats' recipes and only theirs: {state}");
    assert_eq!(state["recipe_mismatch"], false, "{state}");
}

#[test]
fn a_rejection_between_passes_starts_every_idle_line_and_the_recheck_at_once_at_the_next_pass() {
    let mut w = World::new("between-passes");
    live_issue(&mut w);
    say(&w, "rig-a", 1, "42");
    say(&w, "rig-b", 1, "42");
    say(&w, "rig-c", 1, "9");
    say(&w, "rig-d", 1, "8");
    for (rig, answer) in [("rig-a", "30"), ("rig-b", "31"), ("rig-c", "32"), ("rig-d", "33")] {
        say(&w, rig, 2, answer);
        delay_run(&w, &format!("key-{rig}"), 2, 3);
    }
    delay_run(&w, "key-validator", 2, 3);
    w.run_ok(&[]);
    let r = results(&w);
    assert_eq!(r.len(), 1, "{:?}", posted(&w));
    let commit = field(&r[0].raw, "commit").expect("a commit").to_string();
    // hasami rejects 42 after the pass has ended.
    let v = Verdict { commit, answer: Some("42".into()), result: "too-high".into(), wait_seconds: None };
    w.add_comment(DATA, 12, HASAMI, &v.render());
    let before = events(&w).len();
    next_second();
    // A long poll: a line the pass does not start at once waits for a seat to end.
    w.run_ok(&[("AF_HOLD_POLL_SECONDS", "30")]);
    let ev: Vec<String> = events(&w)[before..].to_vec();
    let first_end = ev.iter().position(|e| e.starts_with("END ")).unwrap_or_else(|| panic!("no seat ended: {ev:?}"));
    for key in ["validator", "rig-a", "rig-b", "rig-c", "rig-d"] {
        let start = ev.iter().position(|e| *e == format!("START key-{key}"));
        assert!(start.is_some_and(|s| s < first_end), "{key} starts at once with the feedback: {ev:?}\n{}", w.log("controller.log"));
    }
}

#[test]
fn once_the_part_is_accepted_a_line_that_finished_blind_is_not_started_again_and_an_idle_pass_prepares_nothing() {
    let mut w = World::new("accepted-stops");
    live_issue(&mut w);
    say(&w, "rig-a", 1, "42");
    say(&w, "rig-b", 1, "42");
    delay_run(&w, "key-rig-b", 1, 2);
    say(&w, "rig-c", 1, "9");
    say(&w, "rig-d", 1, "19");
    delay_run(&w, "key-rig-d", 1, 12);
    say(&w, "rig-a", 2, "30");
    say(&w, "rig-b", 2, "30");
    say(&w, "rig-c", 2, "31");
    let mut ran = run_scenario(w, &[("42", "too-high"), ("30", "accepted")]);
    let dirs = round_dirs(&ran.w);
    if ran.ok {
        next_second();
        ran.ok = ran.w.run(&[]).status.success();
    }
    let w = ran.ok();
    assert_eq!(results(w).iter().map(|x| x.answer.as_str()).collect::<Vec<_>>(), ["42", "30"], "{}", w.log("controller.log"));
    assert!(events(w).iter().any(|e| e == "VERDICT accepted"), "{:?}", events(w));
    assert_eq!(starts_of(w, "rig-d"), 1, "rig-d's blind run ended after the part was accepted: {:?}", rig_starts(w));
    assert_eq!(round_dirs(w), dirs, "the pass after acceptance starts no round and retries nothing");
}

#[test]
fn an_agreed_answer_no_push_could_carry_is_commented_at_the_next_pass() {
    let mut w = World::new("retry-next-pass");
    live_issue(&mut w);
    // Every line passes the suite, so none reruns: rig-a and rig-b agree on 30.
    for (rig, answer) in [("rig-a", "30"), ("rig-b", "30"), ("rig-c", "31"), ("rig-d", "32")] {
        behave(&w, rig, &right_on_examples(answer));
    }
    let hook = w.data_bare().join("hooks/pre-receive");
    fs::write(&hook, "#!/bin/sh\necho 'refused by the test' >&2\nexit 1\n").unwrap();
    fs::set_permissions(&hook, fs::Permissions::from_mode(0o755)).unwrap();
    w.run_ok(&[]);
    assert!(results(&w).is_empty(), "no push succeeded, so nothing is commented: {:?}", posted(&w));
    fs::remove_file(&hook).unwrap();
    next_second();
    w.run_ok(&[]);
    let r = results(&w);
    assert_eq!(r.len(), 1, "the next pass comments it: {:?}\n{}", posted(&w), w.log("controller.log"));
    assert_eq!((r[0].answer.as_str(), sorted(&r[0].lines)), ("30", strs(&["rig-a", "rig-b"])), "{}", r[0].raw);
    assert!(stuck_comments(&w).is_empty(), "{:?}", posted(&w));
}

#[test]
fn a_round_reads_the_feedback_it_wrote_while_the_comment_list_still_lags_behind_it() {
    let mut w = World::new("feedback-lag");
    live_issue(&mut w);
    fs::write(w.fake.join("lag-feedback"), "").unwrap();
    say(&w, "rig-a", 1, "42");
    say(&w, "rig-b", 1, "42");
    delay_run(&w, "key-rig-b", 1, 2);
    say(&w, "rig-c", 1, "9");
    say(&w, "rig-d", 1, "8");
    say(&w, "rig-a", 2, "30");
    say(&w, "rig-b", 2, "30");
    delay_run(&w, "key-rig-b", 2, 2);
    say(&w, "rig-c", 2, "7");
    say(&w, "rig-d", 2, "6");
    for (rig, answer) in [("rig-a", "35"), ("rig-b", "36"), ("rig-c", "37"), ("rig-d", "38")] {
        say(&w, rig, 3, answer);
    }
    let ran = run_scenario(w, &[("42", "too-high"), ("30", "too-low")]);
    let w = ran.ok();
    assert_eq!(feedbacks(w).len(), 2, "{:?}\n{}", feedbacks(w), w.log("controller.log"));
    for rig in RIGS {
        let p = prompt(w, rig, 3);
        assert!(p.contains("30") && p.contains("too-low"), "{rig}'s round-2 prompt carries the round-2 feedback: {p}");
    }
}

#[test]
fn a_line_that_ends_while_the_validator_runs_leaves_the_part_showing_the_suite_stage() {
    let mut w = World::new("tower-suite");
    live_issue(&mut w);
    delay_run(&w, "key-validator", 1, 8);
    let (events_file, metrics_file) = (w.fake.join("events"), w.af.join("status/metrics"));
    let sampler = std::thread::spawn(move || {
        let deadline = Instant::now() + Duration::from_secs(60);
        while Instant::now() < deadline {
            let ev = fs::read_to_string(&events_file).unwrap_or_default();
            if ev.lines().filter(|l| l.starts_with("END key-rig-")).count() == RIGS.len() {
                std::thread::sleep(Duration::from_secs(2));
                let ev = fs::read_to_string(&events_file).unwrap_or_default();
                return Some((ev.contains("END key-validator"), fs::read_to_string(&metrics_file).unwrap_or_default()));
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        None
    });
    w.run_ok(&[]);
    let (validator_ended, m) = sampler.join().unwrap().expect("every line ended");
    assert!(!validator_ended, "sampled while the validator still ran");
    assert!(m.contains("af_item_state{kind=\"part\",item=\"day-05-part-1\",state=\"suite\"} 1"), "the part shows the suite stage: {m}");
}

#[test]
fn a_line_held_while_it_runs_finishes_and_a_rejection_restarts_only_the_others() {
    let mut w = World::new("held-mid-part");
    live_issue(&mut w);
    say(&w, "rig-a", 1, "42");
    say(&w, "rig-b", 1, "42");
    delay_run(&w, "key-rig-b", 1, 2);
    say(&w, "rig-c", 1, "9");
    delay_run(&w, "key-rig-c", 1, 8);
    say(&w, "rig-d", 1, "8");
    delay_run(&w, "key-rig-d", 1, 8);
    say(&w, "rig-c", 2, "30");
    say(&w, "rig-d", 2, "30");
    // hasami: once 42 is commented, the hold file names rig-a and rig-b, then 42 is rejected. Both
    // have ended and rig-c and rig-d still run, so the rejection starts the recheck alone.
    let dir = w.issue_dir(DATA, 12);
    let (gh, hold_file) = (w.fake.join("bin/gh"), w.af.join("HOLD"));
    let gate = std::thread::spawn(move || {
        let deadline = Instant::now() + Duration::from_secs(60);
        while Instant::now() < deadline {
            let n = fs::read_to_string(dir.join("flat")).unwrap_or_default().lines().count();
            for i in 1..=n {
                let raw = fs::read_to_string(dir.join(format!("raw.{i}"))).unwrap_or_default();
                if raw.starts_with("factory-result v1\n") && field(&raw, "answer") == Some("42") {
                    fs::write(&hold_file, "rig-a\nrig-b\n").unwrap();
                    let commit = field(&raw, "commit").unwrap().to_string();
                    let v = Verdict { commit, answer: Some("42".into()), result: "too-high".into(), wait_seconds: None };
                    let mut child = Command::new(&gh)
                        .env("FAKE_AUTHOR", HASAMI)
                        .args(["issue", "comment", "12", "--repo", DATA, "--body-file", "-"])
                        .stdin(Stdio::piped())
                        .stdout(Stdio::null())
                        .stderr(Stdio::null())
                        .spawn()
                        .expect("the fake gh runs");
                    child.stdin.take().unwrap().write_all(v.render().as_bytes()).unwrap();
                    let _ = child.wait();
                    return;
                }
            }
            std::thread::sleep(Duration::from_millis(50));
        }
    });
    w.run_ok(&[]);
    gate.join().unwrap();
    assert_eq!(feedbacks(&w).len(), 1, "{}", w.log("controller.log"));
    let ev = events(&w);
    for rig in ["rig-a", "rig-b"] {
        assert_eq!(starts_of(&w, rig), 1, "{rig} is held, so the rejection does not restart it: {ev:?}");
    }
    for rig in ["rig-c", "rig-d"] {
        assert_eq!(starts_of(&w, rig), 2, "{rig} finishes blind and then starts with the feedback: {ev:?}");
    }
    assert!(nth(&ev, "START key-validator", 1) < nth(&ev, "END key-rig-c", 0), "the recheck starts alone at the rejection: {ev:?}");
    let r = results(&w);
    assert_eq!(r.iter().map(|x| x.answer.as_str()).collect::<Vec<_>>(), ["42", "30"], "{:?}", posted(&w));
    // The round started lines, so it shows the solve and check stages.
    let m = metrics(&w);
    assert!(stage_seconds(&m, "solve").is_some() && stage_seconds(&m, "check").is_some(), "{m}");
}

#[test]
fn once_the_validator_ends_with_lines_still_running_the_part_shows_the_solving_stage() {
    let mut w = World::new("tower-solving");
    live_issue(&mut w);
    for rig in RIGS {
        delay_run(&w, &format!("key-{rig}"), 1, 8);
    }
    let (events_file, metrics_file) = (w.fake.join("events"), w.af.join("status/metrics"));
    let sampler = std::thread::spawn(move || {
        let deadline = Instant::now() + Duration::from_secs(60);
        while Instant::now() < deadline {
            if fs::read_to_string(&events_file).unwrap_or_default().contains("END key-validator") {
                std::thread::sleep(Duration::from_secs(2));
                let ev = fs::read_to_string(&events_file).unwrap_or_default();
                return Some((ev.contains("END key-rig-"), fs::read_to_string(&metrics_file).unwrap_or_default()));
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        None
    });
    w.run_ok(&[]);
    let (a_line_ended, m) = sampler.join().unwrap().expect("the validator ended");
    assert!(!a_line_ended, "sampled while every line still ran");
    assert!(m.contains("af_item_state{kind=\"part\",item=\"day-05-part-1\",state=\"solving\"} 1"), "the part shows the solving stage: {m}");
}

#[test]
fn each_run_of_a_line_in_one_pass_starts_in_a_workspace_of_its_own() {
    let w = hold().ok();
    let rounds: Vec<PathBuf> = fs::read_dir(w.af.join("work"))
        .unwrap()
        .filter_map(Result::ok)
        .filter(|e| {
            let name = e.file_name();
            let ts = name.to_str().and_then(|n| n.strip_prefix("day-05-part-1-i12-"));
            ts.is_some_and(|ts| ts.bytes().all(|b| b.is_ascii_digit()))
        })
        .map(|e| e.path())
        .collect();
    for rig in RIGS {
        let workspaces = rounds.iter().filter(|d| d.join(rig).is_dir()).count();
        assert_eq!(workspaces, 2, "{rig} ran twice, each time in a fresh workspace: {rounds:?}");
    }
    // rig-d's restart, after its blind run, takes the round directories rig-c's restart opened,
    // since rig-d had not run in them: a new set is prepared only for a line that has.
    let of = |rig: &str| rounds.iter().filter(|d| d.join(rig).is_dir()).cloned().collect::<BTreeSet<PathBuf>>();
    assert_eq!(of("rig-d"), of("rig-c"), "{rounds:?}");
    assert_eq!(rounds.len(), 2, "two sets of round directories for the pass: {rounds:?}");
}
