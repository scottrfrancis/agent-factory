//! Acceptance tests for B-41 (docs/plan.md#controller): keep solving when a key runs out. A seat
//! whose proxy key has less than $0.50 left is skipped and recorded `budget-out`; a run the proxy
//! refuses for its budget ends as `budget-out`, is never rerun and is no failure; with the
//! validator out an answer reaches the gate by consensus; with the explainer out the explanation
//! is recorded as missing and runs once the key has budget; a build whose solver or validator key
//! is out waits, with no local failure, while the puzzle pass goes on; a spent budget never
//! writes `STOP`; the floor shows a `budget-out` seat as stopped, labelled `budget-out`.
//! Standard library, `factory-core`, `serde_json` and `controller`'s `STUCK_HEADLINE`, with the
//! fakes of B-39: the real `controller` binary runs passes against a fake `gh`, `docker` and
//! `curl` on its PATH and real `git` over local bare repositories.
//!
//! The spec names no interfaces, so these tests fix what the fakes need:
//!
//! * The proxy's `GET http://127.0.0.1:4400/key/info` is answered by the fake `curl` from
//!   `keyinfo.<key>`, `{"info":{"spend":S,"max_budget":B}}`, as the Control Tower's probe reads
//!   it, for the key in the `Authorization: Bearer` header. A key with no such file gets no
//!   answer, and the controller treats it as having budget.
//! * A refused run: the container prints a Claude Code error result and an error on standard
//!   error, both holding the LiteLLM text `Budget has been exceeded!`, and exits 1.
//! * "Recorded" means that text under `$AF_HOME/state` or `$AF_HOME/records` (the part's state
//!   file and the run record's rows) names the seat and says `budget-out`. A missing
//!   explanation is a line there that holds `explanation` or `explainer` and `missing`.
//! * A build issue is `B-41`, in the factory repo, spec `docs/plan.md#controller`. A build run
//!   is a container whose prompt says `build issue B-41`; a local failure is counted in
//!   `$AF_HOME/records/B-41.local-failures`.
//! * A seat's floor entry is `status/status.json`'s `floor.<rig>_state` (4 is stopped) and
//!   `floor.<rig>_label`, which must hold `budget-out`.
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

const FAKE_CURL: &str = r##"#!/bin/sh
F=__F__
hdr=$(cat)
key=$(printf '%s' "$hdr" | sed -n 's/^Authorization: Bearer //p' | head -1)
for a in "$@"; do url=$a; done
echo "$url $key" >> $F/curl.log
case "$url" in
  */key/info)
    [ -n "$key" ] && [ -f "$F/keyinfo.$key" ] || exit 7
    printf '%s\n200' "$(cat $F/keyinfo.$key)";;
  *) exit 7;;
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
ws=; sol=; cs=; pz=; key=; nonet=0; prev=; ev=; out=
for a in "$@"; do
  case "$a" in
    *dst=/evidence*) ev=${a#*src=}; ev=${ev%%,*};;
    *dst=/out*) out=${a#*src=}; out=${out%%,*};;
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

# The explainer: evidence in, files out.
if [ "$key" = key-explainer ]; then
  mkdir -p $F/prompts
  cat > $F/prompts/$key.$$
  [ -n "$ev" ] && [ -n "$out" ] || { echo "NOMOUNTS" >> $F/explainer.log; exit 4; }
  done_list=$(ls $F | grep '^done\.' | sort | tr '\n' ' ')
  comments=$(grep -c 'issue comment' $F/gh.log 2>/dev/null)
  echo "EXPLAINER comments=${comments:-0} done=$done_list" >> $F/explainer.log
  ( cd "$ev" && find . -type f | sed 's|^\./||' | sort ) > $F/evidence-list
  printf '%s\n' '{"type":"system","subtype":"init"}'
  links=
  root=
  for rel in $(cd "$ev" && find . -type d -path '*/rigs/*/day-05' | sed 's|^\./||' | sort); do
    rig=$(basename $(dirname $rel))
    root=${rel%/rigs/*}
    case "$rig" in rig-a) cat_="number theory";; rig-b) cat_=simulation;; *) cat_=parsing;; esac
    mkdir -p "$out/$rel"
    cat > "$out/$rel/DECISION.md" <<'EOF'
---
principle: shift @RIG@
category: @CAT@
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
EOF
    sed -e "s/@RIG@/$rig/g" -e "s/@CAT@/$cat_/g" "$out/$rel/DECISION.md" > "$out/$rel/D.tmp" && mv "$out/$rel/D.tmp" "$out/$rel/DECISION.md"
    if [ -f "$F/exp-bad-pointer.$rig" ]; then printf '\nIt also did this, `T999`, and this, `D9`.\n' >> "$out/$rel/DECISION.md"; fi
    if [ -f "$F/exp-no-limits.$rig" ]; then grep -v '^## Limits' "$out/$rel/DECISION.md" > "$out/$rel/D.tmp"; mv "$out/$rel/D.tmp" "$out/$rel/DECISION.md"; fi
    links="$links
- [$rig](../rigs/$rig/day-05/DECISION.md)"
  done
  mkdir -p "$out/$root/book"
  {
    printf '# Day 5: Doubling\n\n## Part 1\n\nDoubling is a shift.\n\n'
    printf '%s\n' '```mermaid' 'flowchart LR' '  A[input] --> B[double] --> C[answer]' '```' ''
    if [ ! -f "$F/exp-one-diagram" ]; then
      printf '%s\n' '```mermaid' 'flowchart TD' '  X[read] --> Y[print]' '```' ''
    fi
    printf '%s\n' "$links"
    if [ -f "$F/exp-broken-link" ]; then printf '\n[gone](missing-chapter.md)\n'; fi
  } > "$out/$root/book/day-05.md"
  printf '%s\n' '# The book' '' '## By day' '' '- [Day 5: Doubling](day-05.md)' '' '## By category' '' '### number theory' '' '- [Day 5: Doubling](day-05.md)' > "$out/$root/book/README.md"
  printf '%s\n' '{"type":"result","subtype":"success"}'
  exit 0
fi

# A rig container: the validator or a solver, by its proxy key.
[ -n "$key" ] && [ -n "$ws" ] || exit 4
mkdir -p $F/prompts
cat > $F/prompts/$key.$$
case "$key" in key-validator) role=validator;; *) role=solver;; esac
echo "RIG $key $role" >> $F/rigs.log
if [ -f "$F/refuse.$key" ]; then
  printf '%s\n' '{"type":"system","subtype":"init"}'
  printf '%s\n' '{"type":"result","subtype":"error_during_execution","is_error":true,"result":"API Error: 400 Budget has been exceeded! Current cost: 10.01, Max budget: 10.0"}'
  echo "litellm.BadRequestError: Budget has been exceeded! Current cost: 10.01, Max budget: 10.0" >&2
  exit 1
fi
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
  if [ -f "$F/plan.$key" ]; then cp "$F/plan.$key" "$ws/PLAN.md"; else cp "$F/plan.default" "$ws/PLAN.md"; fi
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
touch "$F/done.$key"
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
        let root = std::env::temp_dir().join(format!("b41-{}-{}-{name}", std::process::id(), N.fetch_add(1, Ordering::SeqCst)));
        let _ = fs::remove_dir_all(&root);
        let (fake, home, af, remotes) =
            (root.join("fake"), root.join("home"), root.join("af"), root.join("remotes"));
        for d in [&fake, &home, &af, &remotes, &fake.join("bin"), &fake.join("gh"), &home.join(".config/agent-factory"), &af.join("config")] {
            fs::create_dir_all(d).unwrap();
        }
        script(&fake.join("bin/gh"), FAKE_GH, &fake, &remotes);
        script(&fake.join("bin/docker"), FAKE_DOCKER, &fake, &remotes);
        script(&fake.join("bin/curl"), FAKE_CURL, &fake, &remotes);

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

/// The lines the result comments name, `rigs:` or `rig:`, sorted. B-66: an agreed answer is one
/// comment, and its `rig:` is whichever line printed first.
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

// ---- helpers for the explainer ------------------------------------------------------------------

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

/// Two passes, so a program that starts the explainer on the pass after the lines ended is met,
/// and a program that starts it twice is caught.
fn settle(w: &World) {
    w.run_ok(&[]);
    w.run_ok(&[]);
}

fn explainer_log(w: &World) -> Vec<String> {
    w.log("explainer.log").lines().map(String::from).collect()
}

fn explainer_starts(w: &World) -> usize {
    explainer_log(w).iter().filter(|l| l.starts_with("EXPLAINER")).count()
}

fn explainer_docker_lines(w: &World) -> Vec<String> {
    w.log("docker.log").lines().filter(|l| l.contains("key-explainer")).map(String::from).collect()
}

/// Accepts rig-a's result and runs enough passes for the crates and the explanation to merge.
fn accept_and_merge(w: &mut World) {
    let a = result_of(w, "rig-a");
    accept(w, &a);
    w.run_ok(&[]);
    w.run_ok(&[]);
    w.run_ok(&[]);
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

fn count_mermaid(text: &str) -> usize {
    text.lines().filter(|l| l.trim() == "```mermaid").count()
}

// ---- the explainer container ---------------------------------------------------------------------

// ---- helpers for the budget ----------------------------------------------------------------------

use factory_core::BuildIssue;

fn keyinfo(w: &World, name: &str, spend: f64, budget: f64) {
    fs::write(
        w.fake.join(format!("keyinfo.key-{name}")),
        format!("{{\"info\":{{\"spend\":{spend},\"max_budget\":{budget}}}}}"),
    )
    .unwrap();
}

/// The key has $0.40 left of $10.
fn key_out(w: &World, name: &str) {
    keyinfo(w, name, 9.6, 10.0);
}

/// The key has $5 left of $10.
fn key_ok(w: &World, name: &str) {
    keyinfo(w, name, 5.0, 10.0);
}

/// The proxy refuses this rig's runs for its budget, though `/key/info` showed budget left.
fn refuses(w: &World, rig: &str) {
    fs::write(w.fake.join(format!("refuse.key-{rig}")), "").unwrap();
}

fn texts_under(dir: &Path, out: &mut Vec<String>) {
    for e in fs::read_dir(dir).into_iter().flatten().flatten() {
        let p = e.path();
        if p.is_dir() {
            texts_under(&p, out);
        } else if p.extension().is_some_and(|x| x == "json" || x == "jsonl") {
            if let Ok(t) = fs::read_to_string(&p) {
                out.push(t);
            }
        }
    }
}

/// Every JSON text under `$AF_HOME/state` and `$AF_HOME/records`.
fn recorded(w: &World) -> Vec<String> {
    let mut v = Vec::new();
    texts_under(&w.af.join("state"), &mut v);
    texts_under(&w.af.join("records"), &mut v);
    v
}

fn recorded_budget_out(w: &World, rig: &str) -> bool {
    recorded(w).iter().any(|t| t.contains("budget-out") && t.contains(rig))
}

fn explanation_recorded_missing(w: &World) -> bool {
    recorded(w).iter().flat_map(|t| t.lines().map(String::from).collect::<Vec<_>>()).any(|l| {
        let l = l.to_lowercase();
        (l.contains("explanation") || l.contains("explainer")) && l.contains("missing")
    })
}

fn stop_exists(w: &World) -> bool {
    w.af.join("STOP").exists()
}

fn starts_of(w: &World, key: &str) -> usize {
    rig_starts(w).iter().filter(|k| *k == key).count()
}

fn build_issue(w: &mut World) {
    let body = BuildIssue { id: "B-41".into(), spec: "docs/plan.md#controller".into(), depends_on: vec![] }.render();
    w.add_issue(FACTORY, 7, SCOTT_ACCOUNT, "OPEN", "build", "B-41: keep solving when a key runs out", &format!("{body}\n\nBuild it.\n"));
}

/// How many containers ran on the build issue's prompt.
fn build_runs(w: &World) -> usize {
    let mut n = 0;
    for e in fs::read_dir(w.fake.join("prompts")).into_iter().flatten().flatten() {
        if fs::read_to_string(e.path()).is_ok_and(|t| t.contains("build issue B-41")) {
            n += 1;
        }
    }
    n
}

fn local_failures(w: &World) -> u32 {
    fs::read_to_string(w.af.join("records/B-41.local-failures")).ok().and_then(|s| s.trim().parse().ok()).unwrap_or(0)
}

fn status(w: &World) -> serde_json::Value {
    serde_json::from_str(&fs::read_to_string(w.af.join("status/status.json")).unwrap()).unwrap()
}

fn stuck(w: &World) -> usize {
    w.comments().iter().filter(|(a, b)| a == SCOTT_ACCOUNT && b.starts_with(controller::STUCK_HEADLINE)).count()
}

// ---- a seat whose key is spent is skipped ----------------------------------------------------------

#[test]
fn a_seat_with_less_than_fifty_cents_left_is_skipped_and_recorded_budget_out_the_others_start() {
    let mut w = World::new("skip");
    live_issue(&mut w);
    key_out(&w, "rig-b");
    w.run_ok(&[]);

    assert_eq!(starts_of(&w, "key-rig-b"), 0, "{:?}", rig_starts(&w));
    for k in ["key-validator", "key-rig-a", "key-rig-c"] {
        assert_eq!(starts_of(&w, k), 1, "{k}: {:?}", rig_starts(&w));
    }
    assert!(recorded_budget_out(&w, "rig-b"), "{:?}", recorded(&w));
    assert!(commented_rigs(&w).contains(&"rig-a".to_string()), "the others carry on: {:?}", commented_rigs(&w));
    assert!(!stop_exists(&w));
}

#[test]
fn a_skipped_seat_is_never_rerun_on_later_passes_and_never_makes_the_part_stuck() {
    let mut w = World::new("skip-stays");
    live_issue(&mut w);
    key_out(&w, "rig-b");
    // The others print different wrong answers, so they rerun until their runs are spent.
    constant(&w, "rig-a", "7");
    constant(&w, "rig-c", "8");
    w.run_ok(&[]);
    assert_eq!(stuck(&w), 0, "rig-a and rig-c still have runs left");
    for _ in 0..6 {
        w.run_ok(&[]);
    }
    assert_eq!(starts_of(&w, "key-rig-b"), 0, "{:?}", rig_starts(&w));
    assert_eq!(starts_of(&w, "key-rig-a"), 3, "{:?}", rig_starts(&w));
    assert_eq!(starts_of(&w, "key-rig-c"), 3, "{:?}", rig_starts(&w));
    assert_eq!(stuck(&w), 1, "stuck once the seats that can answer have no run left");
    assert!(!stop_exists(&w));
}

#[test]
fn a_key_with_exactly_fifty_cents_left_still_starts_and_one_with_less_does_not() {
    let mut w = World::new("boundary");
    live_issue(&mut w);
    keyinfo(&w, "rig-b", 9.5, 10.0);
    keyinfo(&w, "rig-c", 9.51, 10.0);
    w.run_ok(&[]);
    assert_eq!(starts_of(&w, "key-rig-b"), 1, "$0.50 left is enough: {:?}", rig_starts(&w));
    assert_eq!(starts_of(&w, "key-rig-c"), 0, "$0.49 left is not: {:?}", rig_starts(&w));
    assert!(recorded_budget_out(&w, "rig-c"));
}

// ---- a run the proxy refuses ---------------------------------------------------------------------

#[test]
fn a_run_the_proxy_refuses_for_its_budget_ends_budget_out_is_not_rerun_and_is_no_failure() {
    let mut w = World::new("refused");
    live_issue(&mut w);
    refuses(&w, "rig-b");
    let out = w.run(&[]);
    assert!(out.status.success(), "a refused run is no failure: {}", String::from_utf8_lossy(&out.stderr));
    for _ in 0..4 {
        w.run_ok(&[]);
    }
    assert_eq!(starts_of(&w, "key-rig-b"), 1, "never rerun: {:?}", rig_starts(&w));
    assert!(recorded_budget_out(&w, "rig-b"), "{:?}", recorded(&w));
    assert!(commented_rigs(&w).contains(&"rig-a".to_string()), "{:?}", commented_rigs(&w));
    assert!(!stop_exists(&w));
}

#[test]
fn a_refused_seat_does_not_stop_the_others_reruns_and_the_part_goes_stuck_only_when_they_are_spent() {
    let mut w = World::new("refused-stuck");
    live_issue(&mut w);
    refuses(&w, "rig-b");
    constant(&w, "rig-a", "7");
    constant(&w, "rig-c", "8");
    w.run_ok(&[]);
    assert_eq!(stuck(&w), 0);
    for _ in 0..6 {
        w.run_ok(&[]);
    }
    assert_eq!(starts_of(&w, "key-rig-b"), 1, "{:?}", rig_starts(&w));
    assert_eq!(starts_of(&w, "key-rig-a"), 3, "{:?}", rig_starts(&w));
    assert_eq!(stuck(&w), 1);
    assert!(!stop_exists(&w));
}

// ---- the validator and the explainer -------------------------------------------------------------

#[test]
fn with_the_validator_out_answers_reach_the_gate_by_consensus_alone() {
    let mut w = World::new("validator-out");
    live_issue(&mut w);
    key_out(&w, "validator");
    constant(&w, "rig-b", "7");
    w.run_ok(&[]);

    assert_eq!(validator_runs(&w), 0, "{:?}", rig_starts(&w));
    assert_eq!(commented_rigs(&w), ["rig-a", "rig-c"], "the two that agree are commented");
    assert!(recorded_budget_out(&w, "validator"), "{:?}", recorded(&w));
    assert_eq!(stuck(&w), 0);
    assert!(!stop_exists(&w));
}

#[test]
fn with_the_validator_out_a_lone_answer_is_not_commented_and_nothing_is_started_for_the_suite() {
    let mut w = World::new("validator-out-lone");
    live_issue(&mut w);
    key_out(&w, "validator");
    constant(&w, "rig-b", "7");
    constant(&w, "rig-c", "8");
    w.run_ok(&[]);
    assert_eq!(validator_runs(&w), 0);
    assert!(commented_rigs(&w).is_empty(), "no suite and no agreement: {:?}", commented_rigs(&w));
}

#[test]
fn with_the_explainer_out_the_explanation_is_recorded_missing_and_runs_once_the_key_has_budget() {
    let w = live_world("explainer-out");
    key_out(&w, "explainer");
    settle(&w);

    assert_eq!(explainer_starts(&w), 0, "{:?}", explainer_log(&w));
    assert!(explanation_recorded_missing(&w), "{:?}", recorded(&w));
    assert!(!commented_rigs(&w).is_empty(), "the part itself went on: {:?}", commented_rigs(&w));
    assert!(!stop_exists(&w));

    key_ok(&w, "explainer");
    settle(&w);
    assert_eq!(explainer_starts(&w), 1, "{:?}", explainer_log(&w));
    settle(&w);
    assert_eq!(explainer_starts(&w), 1, "once: {:?}", explainer_log(&w));
}

// ---- builds wait, puzzles go on ------------------------------------------------------------------

#[test]
fn a_build_whose_validator_key_is_out_waits_with_no_local_failure_while_the_puzzle_pass_runs() {
    let mut w = World::new("build-validator-out");
    build_issue(&mut w);
    live_issue(&mut w);
    key_out(&w, "validator");
    constant(&w, "rig-b", "7");
    let _ = w.run(&[]);

    assert_eq!(build_runs(&w), 0, "the build waits: {:?}", rig_starts(&w));
    assert_eq!(local_failures(&w), 0);
    assert!(!stop_exists(&w));
    assert_eq!(commented_rigs(&w), ["rig-a", "rig-c"], "the puzzle pass went on");
    for _ in 0..4 {
        let _ = w.run(&[]);
    }
    assert_eq!(build_runs(&w), 0, "it keeps waiting, however many passes");
    assert_eq!(local_failures(&w), 0);
    assert!(!stop_exists(&w), "three passes of waiting never stop the line");

    key_ok(&w, "validator");
    let _ = w.run(&[]);
    assert!(build_runs(&w) >= 1, "the build starts once the key has budget again");
}

#[test]
fn a_build_whose_solver_key_is_out_waits_with_no_local_failure_while_the_puzzle_pass_runs() {
    let mut w = World::new("build-solver-out");
    build_issue(&mut w);
    live_issue(&mut w);
    key_out(&w, "rig-a");
    for _ in 0..4 {
        let _ = w.run(&[]);
    }
    assert_eq!(build_runs(&w), 0, "{:?}", rig_starts(&w));
    assert_eq!(local_failures(&w), 0);
    assert!(!stop_exists(&w));
    assert_eq!(starts_of(&w, "key-rig-a"), 0, "rig-a's key is out for the puzzle too");
    assert!(starts_of(&w, "key-rig-b") >= 1 && starts_of(&w, "key-rig-c") >= 1, "{:?}", rig_starts(&w));
    assert!(commented_rigs(&w).contains(&"rig-b".to_string()), "the puzzle pass went on: {:?}", commented_rigs(&w));
}

// ---- STOP and the floor --------------------------------------------------------------------------

#[test]
fn no_spent_budget_ever_writes_stop_not_even_when_every_key_is_out() {
    let mut w = World::new("no-stop");
    live_issue(&mut w);
    build_issue(&mut w);
    for k in ["validator", "explainer", "rig-a", "rig-b", "rig-c"] {
        key_out(&w, k);
    }
    for _ in 0..4 {
        let _ = w.run(&[]);
    }
    assert!(!stop_exists(&w), "a spent budget raises an alert and never stops the line");
    assert!(rig_starts(&w).is_empty(), "nothing starts on a spent key: {:?}", rig_starts(&w));
    assert_eq!(local_failures(&w), 0);
    assert_eq!(status(&w)["floor"]["controller_state"].as_i64().map_or(false, |s| s == 4), false, "the line is not stopped");
}

#[test]
fn the_floor_shows_a_budget_out_seat_as_stopped_labelled_budget_out() {
    let mut w = World::new("floor");
    live_issue(&mut w);
    key_out(&w, "rig-b");
    w.run_ok(&[]);
    let s = status(&w);
    assert_eq!(s["floor"]["rig-b_state"], 4, "{s}");
    let label = s["floor"]["rig-b_label"].as_str().expect("a label");
    assert!(label.contains("budget-out"), "{label}");
    assert!(label.starts_with("rig-b"), "{label}");
    for rig in ["rig-a", "rig-c"] {
        let l = s["floor"][format!("{rig}_label")].as_str().unwrap();
        assert!(!l.contains("budget-out"), "{rig}: {l}");
        assert_ne!(s["floor"][format!("{rig}_state")], 4, "{rig}");
    }
}
