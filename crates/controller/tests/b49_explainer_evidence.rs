//! Acceptance tests for B-49 (docs/plan.md#controller), the explainer: when a rig has no branch
//! for the part's issue and `main` holds its run record for that issue,
//! `2026/records/day-DD-part-P-iN-<rig>-rR.jsonl`, the explainer takes the rig's crate, run
//! directory and record from `main`, from the highest run when there are several, and explains
//! it with the others. A rig with a branch is taken from the branch; a rig with neither is left
//! out. Standard library, `factory-core` and `serde_json`, with the fakes of B-39 (the real
//! `controller` binary runs against a fake `gh` and `docker` on its PATH and real `git` over
//! local bare repositories). The puzzle: "double the number".
//!
//! The fake explainer copies the evidence it was given to `fake/evidence-copy` and lists it in
//! `fake/evidence-list`. Its decision records carry a plan check of 2 sections followed, 1
//! departed, 1 planned test found, 1 test added, 1 unreported departure and 2 gaps. The world
//! has no explainer key until a test calls `enable_explainer`, so the first pass runs the rigs
//! and leaves the explainer for later.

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
  rm -rf $F/evidence-copy; cp -R "$ev" $F/evidence-copy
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

## Plan check

### Sections

- `Approach`: followed (`PLAN.md:1`)
- `Input`: followed (`PLAN.md:1`)
- `Algorithm`: departed (`PLAN.md:1`)

### Planned tests

- `a`: found, passed
- `b`: not found

### Added tests

- `c`: passed

### Departures

- Unreported: reads whole input (`day05/src/main.rs:1`)

### Gaps

- the plan leaves the format open
- the plan leaves the tie open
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
        let root = std::env::temp_dir().join(format!("b39-{}-{}-{name}", std::process::id(), N.fetch_add(1, Ordering::SeqCst)));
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

/// A world with the live issue and rig-a right, rig-b wrong, rig-c crashing on the real input.
fn live_world(name: &str) -> World {
    let mut w = World::new(name);
    live_issue(&mut w);
    behave(&w, "rig-b", WRONG);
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


// ---- the submitted rig's crate ----------------------------------------------------------------

fn enable_explainer(w: &World) {
    let p = w.home.join(".config/agent-factory/env");
    let mut t = fs::read_to_string(&p).unwrap();
    t.push_str("LITELLM_KEY_EXPLAINER=key-explainer\n");
    fs::write(p, t).unwrap();
}

/// All three rigs solve part 1 right and commit their branches; no explainer yet.
fn solved_world(name: &str) -> World {
    let mut w = World::new(name);
    live_issue(&mut w);
    w.run_ok(&[]);
    assert_eq!(explainer_starts(&w), 0, "no explainer key, no explainer");
    w
}

/// Accepts the one result comment (B-66: an agreed answer is one comment) and returns the rig it
/// names in `rig:`, the submitted one. Which line printed first varies from run to run.
fn accept_all(w: &mut World) -> String {
    let results = w.new_results();
    assert_eq!(results.len(), 1, "the agreed answer is one comment: {results:?}");
    accept(w, &results[0]);
    results[0].rig.clone()
}

fn p1_branch(w: &World, rig: &str) -> String {
    let pattern = format!("refs/heads/solve/day-05-part-1-{rig}-i12-*");
    let b: Vec<String> =
        git(&w.data_bare(), &["for-each-ref", "--format=%(refname:short)", &pattern]).lines().map(String::from).collect();
    assert_eq!(b.len(), 1, "one part 1 branch of {rig}: {b:?}");
    b[0].clone()
}

/// The gate deleted the branch after its merge.
fn the_branch_is_gone(w: &World, rig: &str) {
    let b = p1_branch(w, rig);
    git(&w.data_bare(), &["update-ref", "-d", &format!("refs/heads/{b}")]);
}

fn evidence(w: &World) -> Vec<String> {
    w.log("evidence-list").lines().map(String::from).collect()
}

fn evidence_file(w: &World, path: &str) -> Option<String> {
    fs::read_to_string(w.fake.join("evidence-copy").join(path)).ok()
}

fn holds_under(list: &[String], prefix: &str) -> bool {
    list.iter().any(|p| p.starts_with(prefix))
}

fn rig_id(rig: &str, run: u32) -> String {
    format!("day-05-part-1-i12-{rig}-r{run}")
}

/// `path` on `branch`, with the trailing newline `git show` output loses here put back.
fn on_branch(w: &World, branch: &str, path: &str) -> String {
    git(&w.data_bare(), &["show", &format!("refs/heads/{branch}:{path}")]) + "\n"
}

/// The crate, run directories and records of `rig`'s part 1 runs `runs` on `main`.
fn seed_submitted_on_main(w: &World, rig: &str, runs: &[u32], tag: &str) {
    let c = crate_path("2026", rig);
    let mut files: Vec<(String, String)> = vec![
        (format!("{c}/Cargo.toml"), "[workspace]\nmembers = [\"day05\"]\n".into()),
        (format!("{c}/PLAN.md"), format!("plan of {rig} from main, {tag}\n")),
        (format!("{c}/TRANSCRIPT.md"), format!("transcript of {rig} from main, {tag}\n")),
        (format!("{c}/day05/src/main.rs"), format!("fn main() {{ /* {rig} from main, {tag} */ }}\n")),
    ];
    for r in runs {
        let id = rig_id(rig, *r);
        files.push((format!("2026/runs/{id}/stream.jsonl"), format!("run {r} from main, {tag}\n")));
        files.push((
            format!("2026/records/{id}.jsonl"),
            format!("{{\"rig\":\"{rig}\",\"role\":\"solver\",\"run\":{r},\"from\":\"main\",\"tag\":\"{tag}\"}}\n"),
        ));
    }
    let refs: Vec<(&str, &str)> = files.iter().map(|(a, b)| (a.as_str(), b.as_str())).collect();
    seed_main(w, &refs);
}

fn row_of(w: &World, rig: &str) -> serde_json::Value {
    puzzle_rows(w)
        .into_iter()
        .rev()
        .find(|r| r["rig"] == rig && r["role"] == "solver" && r["issue"] == 12)
        .unwrap_or_else(|| panic!("no solver row of {rig}"))
}

fn run_explainer(w: &World) {
    enable_explainer(w);
    w.run_ok(&[]);
    w.run_ok(&[]);
}

#[test]
fn the_explainer_takes_the_submitted_rigs_crate_run_directory_and_record_from_main_and_explains_it_with_the_others() {
    let mut w = solved_world("submitted-gone");
    let sub = accept_all(&mut w);
    w.run_ok(&[]);
    // The gate merged the submitted rig's branch into main and deleted it. Which rig that is
    // depends on which line printed the answer first.
    assert!(main_tree(&w).contains(&format!("{}/day05/src/main.rs", crate_path("2026", &sub))), "the submitted rig's crate reached main");
    the_branch_is_gone(&w, &sub);
    run_explainer(&w);

    assert_eq!(explainer_starts(&w), 1, "{:?}", explainer_log(&w));
    let list = evidence(&w);
    for rig in RIGS {
        let c = crate_path("2026", rig);
        assert!(list.contains(&format!("{c}/day05/src/main.rs")), "the evidence lacks {rig}'s code:\n{list:?}");
        assert!(list.contains(&format!("{c}/PLAN.md")), "the evidence lacks {rig}'s plan");
        assert!(holds_under(&list, &format!("2026/runs/{}/", rig_id(rig, 1))), "the evidence lacks {rig}'s run directory:\n{list:?}");
        assert!(list.contains(&format!("2026/records/{}.jsonl", rig_id(rig, 1))), "the evidence lacks {rig}'s record:\n{list:?}");
    }

    // What the explainer wrote for the submitted rig reached main, with the others'.
    let tree = main_tree(&w);
    for rig in RIGS {
        for f in ["DECISION.md", "README.md"] {
            let p = format!("{}/{f}", crate_path("2026", rig));
            assert!(tree.contains(&p), "main lacks {p}");
        }
    }
    assert!(main_file(&w, &format!("{}/DECISION.md", crate_path("2026", &sub))).contains(&format!("principle: shift {sub}")));
    assert!(main_file(&w, "2026/book/day-05.md").contains(sub.as_str()), "the chapter names the submitted rig");
}

#[test]
fn the_submitted_rigs_row_and_the_chapters_plan_check_table_hold_its_plan_check_counts() {
    let mut w = solved_world("submitted-row");
    let sub = accept_all(&mut w);
    w.run_ok(&[]);
    the_branch_is_gone(&w, &sub);
    run_explainer(&w);

    let other = RIGS.iter().find(|r| **r != sub).unwrap();
    for rig in [*other, sub.as_str()] {
        let row = row_of(&w, rig);
        assert_eq!(row["decision_principle"], format!("shift {rig}"), "{rig}: {row}");
        assert_eq!(row["plan_sections_followed"], 2, "{rig}: {row}");
        assert_eq!(row["plan_sections_departed"], 1, "{rig}: {row}");
        assert_eq!(row["plan_tests_found"], 1, "{rig}: {row}");
        assert_eq!(row["plan_tests_added"], 1, "{rig}: {row}");
        assert_eq!(row["plan_unreported_departures"], 1, "{rig}: {row}");
        assert_eq!(row["plan_gaps"], 2, "{rig}: {row}");
    }
    let chapter = main_file(&w, "2026/book/day-05.md");
    let table_rows: Vec<&str> = chapter.lines().filter(|l| l.trim_start().starts_with("| rig-")).collect();
    assert_eq!(table_rows.len(), 3, "the plan-check table has a row for each of the three rigs:\n{chapter}");
}

#[test]
fn a_rig_with_runs_1_and_2_on_main_is_taken_from_run_2() {
    let w = solved_world("two-runs");
    the_branch_is_gone(&w, "rig-a");
    seed_submitted_on_main(&w, "rig-a", &[1, 2], "twice");
    run_explainer(&w);

    let list = evidence(&w);
    let c = crate_path("2026", "rig-a");
    assert!(list.contains(&format!("2026/records/{}.jsonl", rig_id("rig-a", 2))), "run 2's record:\n{list:?}");
    assert!(holds_under(&list, &format!("2026/runs/{}/", rig_id("rig-a", 2))), "run 2's run directory:\n{list:?}");
    assert!(!list.iter().any(|p| p.contains(&rig_id("rig-a", 1))), "nothing of run 1:\n{list:?}");
    assert_eq!(evidence_file(&w, &format!("2026/runs/{}/stream.jsonl", rig_id("rig-a", 2))), Some("run 2 from main, twice\n".into()));
    assert_eq!(evidence_file(&w, &format!("{c}/day05/src/main.rs")), Some("fn main() { /* rig-a from main, twice */ }\n".into()));
    assert!(holds_under(&list, "2026/rigs/rig-b/") && holds_under(&list, "2026/rigs/rig-c/"), "the others too:\n{list:?}");
}

#[test]
fn a_rig_with_both_a_branch_and_a_record_on_main_is_taken_from_the_branch_and_one_with_only_the_record_from_main() {
    let w = solved_world("branch-and-main");
    let branch = p1_branch(&w, "rig-a");
    the_branch_is_gone(&w, "rig-b");
    // main holds another crate of rig-a and the record of a later run of the same issue, and
    // rig-b's crate and record.
    seed_submitted_on_main(&w, "rig-a", &[2], "later");
    seed_submitted_on_main(&w, "rig-b", &[1], "gone");
    run_explainer(&w);

    let list = evidence(&w);
    let c = crate_path("2026", "rig-a");
    for f in ["day05/src/main.rs", "PLAN.md"] {
        let path = format!("{c}/{f}");
        assert_eq!(evidence_file(&w, &path), Some(on_branch(&w, &branch, &path)), "{f} comes from {branch}");
    }
    assert!(list.contains(&format!("2026/records/{}.jsonl", rig_id("rig-a", 1))), "the branch's record:\n{list:?}");
    assert!(!list.iter().any(|p| p.contains(&rig_id("rig-a", 2))), "nothing of main's run 2:\n{list:?}");
    // rig-b has no branch: its crate comes from main.
    assert_eq!(
        evidence_file(&w, &format!("{}/day05/src/main.rs", crate_path("2026", "rig-b"))),
        Some("fn main() { /* rig-b from main, gone */ }\n".into()),
        "{list:?}"
    );
}

#[test]
fn a_rig_with_neither_a_branch_nor_a_record_for_the_issue_on_main_is_left_out_and_the_others_are_explained() {
    let w = solved_world("neither");
    the_branch_is_gone(&w, "rig-b");
    seed_submitted_on_main(&w, "rig-b", &[1], "gone");
    the_branch_is_gone(&w, "rig-c");
    // main holds a crate of rig-c and the record of an older issue, not of this one.
    let c = crate_path("2026", "rig-c");
    let (code, plan) = (format!("{c}/day05/src/main.rs"), format!("{c}/PLAN.md"));
    seed_main(
        &w,
        &[
            (code.as_str(), "fn main() {}\n"),
            (plan.as_str(), "plan of an older run\n"),
            ("2026/records/day-05-part-1-i6-rig-c-r1.jsonl", "{\"rig\":\"rig-c\",\"role\":\"solver\"}\n"),
            ("2026/runs/day-05-part-1-i6-rig-c-r1/stream.jsonl", "older\n"),
        ],
    );
    run_explainer(&w);

    assert_eq!(explainer_starts(&w), 1, "the others are still explained: {:?}", explainer_log(&w));
    let list = evidence(&w);
    assert!(holds_under(&list, "2026/rigs/rig-a/") && holds_under(&list, "2026/rigs/rig-b/"), "{list:?}");
    assert!(!list.iter().any(|p| p.contains("rig-c")), "nothing of rig-c is in the evidence:\n{list:?}");
    assert!(!main_tree(&w).contains(&format!("{c}/DECISION.md")), "no decision record for rig-c");
    assert!(row_of(&w, "rig-c").get("decision_principle").is_none(), "no explainer fields in rig-c's row");
    assert!(row_of(&w, "rig-b").get("decision_principle").is_some(), "rig-b is explained from main");
}
