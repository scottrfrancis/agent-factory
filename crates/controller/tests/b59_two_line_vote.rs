//! Acceptance tests for B-59, controller side (docs/plan.md#controller): every shipped answer is
//! a vote of two lines, and the vote is taken as each seat ends. On a live or backfill part a
//! single line that passes the suite is not commented; an answer is commented, once and naming
//! the lines that printed it (B-66), when two different lines print it on the real input inside the bounds,
//! as soon as the second seat ends and while other seats still run, with `gate_path` `consensus`.
//! The other line's answer may come from an earlier round, and a seat that ends after the
//! agreement adds no second comment for any line. A rerun comments each line's answer that
//! passes the suite inside the bounds on its own, and an empty suite counts as passed there.
//!
//! The harness is B-56's (three rigs; rig-a and rig-b share a model) with two additions of the
//! B-25 kind: the fakes append `COMMENT <rig>` and `END <proxy key>` to `$F/events`, and the fake
//! `docker` sleeps `$F/delay.<proxy key>[.<n>]` seconds and takes a solver's behaviour from
//! `$F/sol.<proxy key>[.<n>]`, `<n>` being that key's n-th container start (so a second round can
//! differ from the first). The validator writes `$F/suite/*` when that directory exists.
//!
//! Interfaces fixed here: a rig's committed row says `"gate_path": "consensus"` when it was
//! commented by agreement and lists the examples it failed in `failed_examples`; a rerun's empty
//! suite is a part suite directory holding the `.validated` marker and no cases.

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
  echo "COMMENT $(printf '%s' "$text" | sed -n 's/^rig: //p' | head -1)" >> $F/events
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
nrun=$(grep -c "^RIG $key " $F/rigs.log)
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
        let root = std::env::temp_dir().join(format!("b59-{}-{}-{name}", std::process::id(), N.fetch_add(1, Ordering::SeqCst)));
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

    /// Result comments the program posted (not the seeded ones).
    fn new_results(&self) -> Vec<ResultComment> {
        self.new_results_on(12)
    }

    fn new_agreed(&self) -> Vec<AgreedResult> {
        self.new_agreed_on(12)
    }

    /// Result comments the program posted on one data issue (not the seeded ones).
    fn new_results_on(&self, issue: u64) -> Vec<ResultComment> {
        let seeded = self.seeded.iter().find(|s| s.0 == DATA && s.1 == issue).map_or(0, |s| s.2);
        self.comments_on(issue)
            .into_iter()
            .skip(seeded)
            .filter_map(|(a, b)| ResultComment::parse(&a, &b).ok())
            .collect()
    }

    /// Like `new_results_on`, with each comment's `rigs:` (B-66: an agreed answer is one comment).
    fn new_agreed_on(&self, issue: u64) -> Vec<AgreedResult> {
        let seeded = self.seeded.iter().find(|s| s.0 == DATA && s.1 == issue).map_or(0, |s| s.2);
        self.comments_on(issue)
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

const DEFAULT_PLAN: &str = "---\nprinciple: doubling\ncategory: number theory\ncues:\n  - \"Double the number\"\n---\n\n# Plan\n\n## Reasoning\n\nThe text says double.\n\n## Decisions\n\n### D1: chose u64\n\nWhy: the input is small.\n\n### D2: no table\n\nSet aside: a lookup table.\n\n## Self-test\n\nAll tests ran.\n";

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
    commented_rigs_on(w, 12)
}

fn commented_rigs_on(w: &World, issue: u64) -> Vec<String> {
    // The lines each comment names, `rigs:` or `rig:`. B-66: an agreed answer is one comment, and
    // its `rig:` is whichever line printed first.
    let mut v: Vec<String> = w.new_agreed_on(issue).iter().flat_map(|a| a.lines()).collect();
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
    // A rig that ran twice has a row on each run's branch: the newest run's row wins.
    committed_rows(w)
        .into_iter()
        .filter(|r| r["rig"] == rig && r["role"] == "solver")
        .max_by_key(|r| r["run"].as_u64().unwrap_or(0))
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

/// The result comment that names `rig` among its lines (B-66).
fn result_of(w: &World, rig: &str) -> ResultComment {
    w.new_agreed()
        .into_iter()
        .find(|a| a.lines().iter().any(|l| l == rig))
        .map(|a| a.result)
        .unwrap_or_else(|| panic!("no result comment names {rig}"))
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

// ---- B-59 helpers ---------------------------------------------------------------------------

const RIGS: [&str; 3] = ["rig-a", "rig-b", "rig-c"];

fn delay(w: &World, key: &str, seconds: u64) {
    fs::write(w.fake.join(format!("delay.{key}")), format!("{seconds}\n")).unwrap();
}

/// A delay for the key's n-th container start only.
fn delay_run(w: &World, key: &str, n: u32, seconds: u64) {
    fs::write(w.fake.join(format!("delay.{key}.{n}")), format!("{seconds}\n")).unwrap();
}

/// What the rig's n-th container start does.
fn behave_run(w: &World, rig: &str, n: u32, body: &str) {
    fs::write(w.fake.join(format!("sol.key-{rig}.{n}")), format!("{body}\n")).unwrap();
}

fn events(w: &World) -> Vec<String> {
    w.log("events").lines().map(|l| l.to_string()).collect()
}

fn positions(ev: &[String], line: &str) -> Vec<usize> {
    ev.iter().enumerate().filter(|(_, e)| *e == line).map(|(i, _)| i).collect()
}

fn first(ev: &[String], line: &str) -> usize {
    *positions(ev, line).first().unwrap_or_else(|| panic!("no event {line:?} in {ev:?}"))
}

fn nth(ev: &[String], line: &str, n: usize) -> usize {
    *positions(ev, line).get(n).unwrap_or_else(|| panic!("no event {line:?} number {n} in {ev:?}"))
}

/// The positions of the `COMMENT <rig>` events: one for each result comment, whichever line is
/// its `rig:`.
fn comment_events(ev: &[String]) -> Vec<usize> {
    ev.iter().enumerate().filter(|(_, e)| e.starts_with("COMMENT rig-")).map(|(i, _)| i).collect()
}

fn answers(w: &World) -> Vec<(String, Option<String>)> {
    w.new_results().into_iter().map(|r| (r.rig, r.answer)).collect()
}

fn assert_consensus_row(w: &World, rig: &str) {
    let row = committed_row_of(w, rig);
    assert_eq!(row["gate_path"], "consensus", "{rig}: {row}");
}

fn backfill_issue(w: &mut World) {
    issue_with(w, 12, 1, "puzzle day-05 part-1 backfill");
}

// ---- live and backfill parts ------------------------------------------------------------------

#[test]
fn a_lone_line_that_passes_the_suite_is_not_commented_on_a_live_part() {
    let mut w = World::new("lone-live");
    live_issue(&mut w);
    behave(&w, "rig-a", DOUBLE);
    behave(&w, "rig-b", WRONG);
    behave(&w, "rig-c", CRASH_ON_REAL);
    w.run_ok(&[]);
    assert!(commented_rigs(&w).is_empty(), "one line is not a vote: {:?}\n{}", w.new_results(), w.log("controller.log"));
}

#[test]
fn a_lone_line_that_passes_the_suite_is_not_commented_on_a_backfill_part() {
    let mut w = World::new("lone-backfill");
    backfill_issue(&mut w);
    behave(&w, "rig-a", DOUBLE);
    behave(&w, "rig-b", WRONG);
    behave(&w, "rig-c", CRASH_ON_REAL);
    w.run_ok(&[]);
    assert!(commented_rigs(&w).is_empty(), "one line is not a vote: {:?}", w.new_results());
}

#[test]
fn two_lines_on_one_model_that_agree_are_commented_once_naming_each_by_consensus() {
    // rig-a and rig-b both run claude-opus-5-5, and still count as two lines.
    let mut w = World::new("same-model-pair");
    live_issue(&mut w);
    behave(&w, "rig-a", DOUBLE);
    behave(&w, "rig-b", DOUBLE);
    behave(&w, "rig-c", WRONG);
    w.run_ok(&[]);
    assert_eq!(commented_rigs(&w), ["rig-a", "rig-b"], "{}", w.log("controller.log"));
    assert_eq!(w.new_results().len(), 1, "one comment for the agreed answer");
    for r in w.new_results() {
        assert_eq!(r.answer.as_deref(), Some("42"));
    }
    assert_consensus_row(&w, "rig-a");
    assert_consensus_row(&w, "rig-b");
}

#[test]
fn two_lines_agreeing_while_failing_an_example_are_commented_before_a_slow_third_seat_ends() {
    let mut w = World::new("pair-before-slow");
    live_issue(&mut w);
    behave(&w, "rig-a", WRONG_ON_EXAMPLES_42);
    behave(&w, "rig-b", WRONG_ON_EXAMPLES_42);
    constant(&w, "rig-c", "9");
    delay(&w, "key-rig-c", 7);
    w.run_ok(&[]);

    let ev = events(&w);
    let slow_ends = first(&ev, "END key-rig-c");
    let comments = comment_events(&ev);
    assert_eq!(comments.len(), 1, "one comment for the agreed answer: {ev:?}");
    assert!(comments[0] < slow_ends, "the answer is commented once two lines agree, not when rig-c ends: {ev:?}");
    assert_eq!(commented_rigs(&w), ["rig-a", "rig-b"]);
    for rig in ["rig-a", "rig-b"] {
        assert_consensus_row(&w, rig);
        let failed = committed_row_of(&w, rig)["failed_examples"].as_array().map_or(0, Vec::len);
        assert!(failed > 0, "{rig} failed the examples and its row says so");
    }
}

#[test]
fn a_pair_outside_the_bounds_is_left_and_a_later_pair_inside_them_is_commented_while_a_seat_runs() {
    let mut w = World::new("bounds-then-pair");
    live_issue(&mut w);
    seed_rejection(&mut w, "rig-c", "42", "too-high");
    // Round 1: rig-a and rig-b agree on 42, which the bounds rule out. Round 2, opened by a second
    // rejection (B-66 runs each line once in a held round; hand edit): they move to 30 one after
    // the other while rig-c is still running.
    behave(&w, "rig-a", WRONG_ON_EXAMPLES_42);
    behave(&w, "rig-b", WRONG_ON_EXAMPLES_42);
    constant(&w, "rig-c", "9");
    behave_run(&w, "rig-a", 2, "echo 30");
    behave_run(&w, "rig-b", 2, "echo 30");
    delay_run(&w, "key-rig-b", 2, 2);
    delay_run(&w, "key-rig-c", 2, 9);
    w.run_ok(&[]);
    assert!(commented_rigs(&w).is_empty(), "round 1: 42 is out of the bounds: {:?}", w.new_results());
    // AoC rejects rig-c's 9 as too low, which opens round 2 with bounds of 9 to 42.
    let r = ResultComment {
        kind: "puzzle".into(),
        part: Some(1),
        rig: "rig-c".into(),
        branch: "solve/day-05-rig-c-low".into(),
        base: H40.into(),
        commit: H40.into(),
        answer: Some("9".into()),
        tests: None,
    };
    w.add_comment(DATA, 12, SCOTT_ACCOUNT, &r.render());
    let v = Verdict { commit: H40.into(), answer: Some("9".into()), result: "too-low".into(), wait_seconds: None };
    w.add_comment(DATA, 12, HASAMI, &v.render());
    next_second();
    w.run_ok(&[]);

    assert!(answers(&w).iter().all(|(_, a)| a.as_deref() == Some("30")), "42 is out of the bounds: {:?}", answers(&w));
    assert_eq!(commented_rigs(&w), ["rig-a", "rig-b"], "{}", w.log("controller.log"));
    let ev = events(&w);
    let slow_ends = nth(&ev, "END key-rig-c", 1);
    let comments = comment_events(&ev);
    assert_eq!(comments.len(), 1, "one comment for the agreed answer: {ev:?}");
    assert!(comments[0] < slow_ends, "the pair is commented before rig-c's second run ends: {ev:?}");
}

#[test]
fn an_answer_that_agrees_with_an_earlier_round_is_commented_when_its_seat_ends_and_not_twice() {
    let mut w = World::new("earlier-round");
    live_issue(&mut w);
    // Round 1: rig-a prints 42 (failing the examples), the others differ. Round 2: rig-b moves to
    // 42 at once while rig-a's second run is still going, and rig-c is slower still.
    behave(&w, "rig-a", WRONG_ON_EXAMPLES_42);
    constant(&w, "rig-b", "9");
    constant(&w, "rig-c", "8");
    behave_run(&w, "rig-b", 2, WRONG_ON_EXAMPLES_42);
    delay_run(&w, "key-rig-a", 2, 5);
    delay_run(&w, "key-rig-c", 2, 10);
    w.run_ok(&[]);
    assert!(commented_rigs(&w).is_empty(), "round 1: no two lines agree: {:?}", w.new_results());
    next_second();
    w.run_ok(&[]);

    let ev = events(&w);
    let a_second = nth(&ev, "END key-rig-a", 1);
    let comments = comment_events(&ev);
    assert_eq!(comments.len(), 1, "one comment for the agreed answer: {ev:?}");
    assert!(comments[0] < a_second, "the answer is commented as rig-b's seat ends: {ev:?}");
    assert!(comments[0] < nth(&ev, "END key-rig-c", 1), "and before rig-c's second run ends: {ev:?}");
    assert_eq!(commented_rigs(&w), ["rig-a", "rig-b"], "it names both lines: {:?}\n{}", answers(&w), w.log("controller.log"));
    assert_eq!(w.posted_by_program(), 1, "and is posted once");
    assert_consensus_row(&w, "rig-a");
    assert_consensus_row(&w, "rig-b");
}

#[test]
fn a_seat_that_ends_after_the_agreement_adds_no_comment_but_has_its_crate_pushed_and_row_written() {
    let mut w = World::new("late-seat");
    live_issue(&mut w);
    for rig in RIGS {
        behave(&w, rig, WRONG_ON_EXAMPLES_42);
    }
    delay(&w, "key-rig-c", 7);
    w.run_ok(&[]);

    let ev = events(&w);
    let slow_ends = first(&ev, "END key-rig-c");
    let comments = comment_events(&ev);
    assert_eq!(comments.len(), 1, "one comment for the agreed answer: {ev:?}");
    assert!(comments[0] < slow_ends, "it is written when the pair agrees: {ev:?}");
    assert_eq!(commented_rigs(&w), ["rig-a", "rig-b"], "rig-c printed it after the comment and is not named");
    assert_eq!(w.posted_by_program(), 1, "rig-c's seat ending adds no comment");
    assert!(
        !branches_holding(&w, &crate_path("2026", "rig-c")).is_empty(),
        "rig-c's crate is on its branch: {}",
        w.log("controller.log")
    );
    assert_consensus_row(&w, "rig-c");
}

/// A round's work directory is named by the second it starts in, so passes are a second apart.
fn next_second() {
    std::thread::sleep(Duration::from_millis(1100));
}

// ---- reruns -----------------------------------------------------------------------------------

/// A rerun of part 1 naming `rigs`, whose newest earlier run left an empty suite.
fn rerun_with_empty_suite(name: &str, rigs: &[&str]) -> World {
    let mut w = World::new(name);
    let mut labels = String::from("puzzle day-05 part-1 rerun");
    for r in rigs {
        labels.push_str(&format!(" rig:{r}"));
    }
    issue_with(&mut w, 12, 1, &labels);
    earlier_suite(&w, 1, 9, &[]);
    w
}

#[test]
fn a_lone_line_on_a_rerun_with_an_empty_suite_is_commented() {
    let w = rerun_with_empty_suite("rerun-empty-lone", &["rig-a"]);
    behave(&w, "rig-a", DOUBLE);
    w.run_ok(&[]);
    assert_eq!(commented_rigs(&w), ["rig-a"], "an empty suite counts as passed on a rerun: {}", w.log("controller.log"));
    assert_eq!(w.new_results()[0].answer.as_deref(), Some("42"));
}

#[test]
fn on_a_rerun_each_line_inside_the_bounds_is_commented_on_its_own_and_one_outside_is_not() {
    let mut w = rerun_with_empty_suite("rerun-empty-bounds", &["rig-a", "rig-b"]);
    seed_rejection(&mut w, "rig-c", "42", "too-high");
    behave(&w, "rig-a", DOUBLE);
    constant(&w, "rig-b", "30");
    w.run_ok(&[]);
    assert_eq!(commented_rigs(&w), ["rig-b"], "42 is out of the bounds, 30 is inside: {}", w.log("controller.log"));
}

// ---- a lone passer ----------------------------------------------------------------------------

#[test]
fn a_lone_round_1_passer_is_commented_with_a_consensus_row_when_another_line_prints_its_answer_in_round_2() {
    let mut w = World::new("joined-passer");
    live_issue(&mut w);
    behave(&w, "rig-a", DOUBLE);
    behave(&w, "rig-b", WRONG);
    behave(&w, "rig-c", CRASH_ON_REAL);
    behave_run(&w, "rig-b", 2, DOUBLE);
    w.run_ok(&[]);
    assert!(commented_rigs(&w).is_empty(), "round 1: rig-a passes alone: {:?}", w.new_results());
    next_second();
    w.run_ok(&[]);

    assert_eq!(commented_rigs(&w), ["rig-a", "rig-b"], "{}", w.log("controller.log"));
    assert_eq!(w.posted_by_program(), 1, "one comment names both lines");
    let a = result_of(&w, "rig-a");
    assert_eq!(a.answer.as_deref(), Some("42"));
    assert_eq!(w.new_results().len(), 1);
    for (rig, run) in [("rig-a", "r1"), ("rig-b", "r2")] {
        let pattern = format!("refs/heads/solve/day-05-part-1-{rig}-i12-{run}");
        let found = git(&w.data_bare(), &["for-each-ref", "--format=%(refname:short)", &pattern]);
        assert_eq!(found.lines().count(), 1, "{rig}'s {run} branch is pushed: {found:?}");
    }
    assert_consensus_row(&w, "rig-a");
    assert_consensus_row(&w, "rig-b");
    // The pass that joins rig-a also writes rig-a's row for the consensus in the factory's own
    // records, from its round-1 run (hand edit, B-59 mutation report).
    let joined: Vec<_> = puzzle_rows(&w)
        .into_iter()
        .filter(|r| r["rig"] == "rig-a" && r["role"] == "solver" && r["gate_path"] == "consensus")
        .collect();
    assert_eq!(joined.len(), 1, "one consensus row for rig-a: {joined:?}");
    let r = &joined[0];
    assert_eq!(r["answer"], "42", "{r}");
    assert_eq!(r["failed_examples"], serde_json::json!([]), "{r}");
    assert!(r["verdict"].as_str().unwrap_or("").starts_with("consensus on 42"), "{r}");
}

#[test]
fn a_lone_passer_with_no_partner_is_commented_stuck_once_and_no_answer_is_commented() {
    let mut w = World::new("lone-stuck");
    live_issue(&mut w);
    behave(&w, "rig-a", DOUBLE);
    constant(&w, "rig-b", "7");
    constant(&w, "rig-c", "9");
    for _ in 0..8 {
        next_second();
        w.run_ok(&[]);
        if !stuck_comments(&w).is_empty() {
            break;
        }
    }
    assert_eq!(stuck_comments(&w).len(), 1, "stuck once every line is out of runs: {}", w.log("controller.log"));
    next_second();
    w.run_ok(&[]);
    next_second();
    w.run_ok(&[]);
    assert_eq!(stuck_comments(&w).len(), 1, "and never again");
    assert!(commented_rigs(&w).is_empty(), "no answer reached the gate: {:?}", w.new_results());
}
