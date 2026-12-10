//! The world of B-78's acceptance tests (docs/plan.md#lines-as-graphs): the real `controller`
//! binary runs a pass against a fake `gh` holding the data repo's issues, real git remotes for the
//! data and factory repos, and a fake `docker` that plays every container. The fakes are B-74's
//! (tests/b74_built_after_the_wall.rs), with the rig container rewritten for graph seats.
//!
//! The fake `docker` tells rig containers apart by their proxy key, as B-74's does, and counts each
//! key's containers in order, so a graph seat's nodes are its line's containers 1, 2, 3 and on. For
//! container `n` of key `K` it keeps, under `$F/c/K.n/`:
//!
//! * `stdin`, the prompt it was given; `argv`, its arguments one to a line; `who`, its harness
//!   (from the program after the image name: `claude` is `claude-code`) and its model (`--model`);
//! * `append`, the file a Claude Code seat finds at `/layers/append-system-prompt.md`, when mounted;
//! * `files`, the workspace's files when it started, `target/` aside, and `snap/`, a copy of them.
//!
//! It then runs `$F/node.K.n.sh` in the workspace (with `WS` and `F` set) when the test wrote one,
//! or else does what B-74's solver does: writes the crate, `solution.sh` (doubling, or
//! `$F/sol.K`) and `PLAN.md`. It prints `$F/stream.K.n` when the test wrote one, or else a short
//! stream in the harness's own format with one tool call. `$F/bigtokens.K.n` adds a line whose
//! usage is over any small budget, and `$F/hang.K.n` makes it sleep until it is stopped. `events`
//! gets `START K n` and `END K n` lines, and the fake `gh` adds `COMMENT <rig>` lines.
//!
//! The prompt files are fixtures in `$AF_HOME/prompts`, where the controller run from `$AF_HOME`
//! finds them: each op's recipe part, each harness's and each model's adapter, a user prompt for
//! every harness and op, and a one-session user prompt for every harness, each with a marker that
//! says which file it is.
#![allow(dead_code)]

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use factory_core::{PuzzleIssue, ResultComment};

pub const HASAMI: &str = "hasami-scootersoft";
pub const DATA: &str = "agent-factory-data";
pub const FACTORY: &str = "agent-factory";
pub const PUZZLE_TEXT: &str = "Double the number you are given.\n";

static N: AtomicUsize = AtomicUsize::new(0);

// ---- the prompt fixtures ----------------------------------------------------------------------

pub const HARNESSES: [&str; 3] = ["pi", "claude-code", "codex"];
pub const MODELS: [&str; 6] = ["claude-opus-5-5", "claude-haiku-5-5", "kimi-k3", "coder", "workhorse", "glm-5.4"];
pub const OPS: [&str; 3] = ["plan", "build", "review"];

/// `prompts/recipe/<op>.md`.
pub fn recipe(op: &str) -> String {
    format!("RECIPE-{}: the {op} part of the recipe.\n", op.to_uppercase())
}

/// `prompts/harness/<harness>.md`.
pub fn harness_adapter(h: &str) -> String {
    format!("HARNESS-ADAPTER-{h}: how to work in {h}.\n")
}

/// `prompts/model/<model>.md`.
pub fn model_adapter(m: &str) -> String {
    format!("MODEL-ADAPTER-{m}: how {m} works best.\n")
}

/// `prompts/user/<harness>-<op>.md`, a node's user prompt.
pub fn node_template(h: &str, op: &str) -> String {
    format!("USER-{h}-{op} for day {{day}} part {{part}}.\nFEEDBACK<{{feedback}}>\n")
}

/// The first line of a node's filled user prompt on day 5.
pub fn node_prompt_head(h: &str, op: &str, part: u8) -> String {
    format!("USER-{h}-{op} for day 5 part {part}.")
}

/// `prompts/user/<harness>.md`, a one-session seat's user prompt.
pub fn whole_template(h: &str) -> String {
    format!("USER-{h}-WHOLE for day {{day}} part {{part}}.\nFEEDBACK<{{feedback}}>\n")
}

pub fn write_prompts(root: &Path) {
    let put = |rel: &str, text: &str| {
        let p = root.join(rel);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, text).unwrap();
    };
    for op in OPS {
        put(&format!("recipe/{op}.md"), &recipe(op));
    }
    for h in HARNESSES {
        put(&format!("harness/{h}.md"), &harness_adapter(h));
        put(&format!("user/{h}.md"), &whole_template(h));
        for op in OPS {
            put(&format!("user/{h}-{op}.md"), &node_template(h, op));
        }
    }
    for m in MODELS {
        put(&format!("model/{m}.md"), &model_adapter(m));
    }
}

// ---- the graphs -------------------------------------------------------------------------------

/// The feedback of [`GRAPH_B`]'s review loop.
pub const REVIEW_FEEDBACK: &str =
    "A reviewer read your build against PLAN.md and wrote REVIEW.md in /work. Address each finding there, then stop.";

/// The plan's graph for line B, on the harnesses dev runs today: the plan on pi, the build on
/// Claude Code and the review on Codex, each on its own model.
pub const GRAPH_B: &str = r#"# plan, build, review
nodes = [
  { id = "B1", op = "plan",   harness = "pi",          model = "claude-opus-5-5",  provider = "litellm" },
  { id = "B2", op = "build",  harness = "claude-code", model = "claude-haiku-5-5", provider = "litellm" },
  { id = "B3", op = "review", harness = "codex",       model = "kimi-k3",          provider = "litellm" },
]
edges = [
  { from = "B1", to = "B2", keep = ["PLAN.md", "TESTS.md"] },
  { from = "B2", to = "B3", keep = "all" },
  { from = "B3", to = "B2", keep = ["REVIEW.md"], max = 1,
    when = { file = "REVIEW.md", first_line = "verdict: changes" },
    feedback = "A reviewer read your build against PLAN.md and wrote REVIEW.md in /work. Address each finding there, then stop." },
  { from = "B3", to = "inspect", keep = ["REVIEW.md"] },
]
rework_from = "B2"
rework_keep = ["PLAN.md", "TESTS.md"]
"#;

/// The (harness, model) of each of [`GRAPH_B`]'s nodes.
pub const B1: (&str, &str) = ("pi", "claude-opus-5-5");
pub const B2: (&str, &str) = ("claude-code", "claude-haiku-5-5");
pub const B3: (&str, &str) = ("codex", "kimi-k3");

/// Line B as a graph, line C as one session.
pub const RIGS_B_GRAPH: &str = "{
  rigs = {
    rig-b = { graph = \"b\" },
    rig-c = { harness = \"pi\", model = \"coder\", provider = \"litellm\" },
  },
}
";

/// A one-session line B and line C, with no graph.
pub const RIGS_ONE_SESSION: &str = "{
  rigs = {
    rig-b = { harness = \"pi\", model = \"claude-opus-5-5\", provider = \"litellm\" },
    rig-c = { harness = \"pi\", model = \"coder\", provider = \"litellm\" },
  },
}
";

// ---- the fakes --------------------------------------------------------------------------------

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
        t=$F/mergework; rm -rf $t
        git clone -q "__REMOTES__/$repo.git" $t || exit 1
        cd $t || exit 1
        export GIT_CONFIG_GLOBAL=/dev/null
        git -c user.name=gh -c user.email=gh@x.invalid merge -q --no-ff -m "merge $head" "origin/$head" || exit 1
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
ws=; sol=; cs=; pz=; key=; nonet=0; prev=; ev=; out=; detached=0; cname=; layers=; prog=; model=
for a in "$@"; do
  case "$a" in
    *dst=/evidence*) ev=${a#*src=}; ev=${ev%%,*};;
    *dst=/out*) out=${a#*src=}; out=${out%%,*};;
    *dst=/work*) ws=${a#*src=}; ws=${ws%%,*};;
    *dst=/solution*) sol=${a#*src=}; sol=${sol%%,*};;
    *dst=/case*) cs=${a#*src=}; cs=${cs%%,*};;
    *dst=/puzzle*) pz=${a#*src=}; pz=${pz%%,*};;
    *dst=/layers*) layers=${a#*src=}; layers=${layers%%,*};;
    *_API_KEY=*) key=${a#*=};;
    -d|--detach) detached=1;;
  esac
  [ "$prev" = "--name" ] && cname=$a
  [ "$prev" = "--network" ] && [ "$a" = none ] && nonet=1
  [ "$prev" = "af-puzzle:stage0" ] && [ -z "$prog" ] && prog=$a
  [ "$prev" = "--model" ] && [ -z "$model" ] && model=$a
  prev=$a
done

# A node on another image: its program is the first argument naming a harness.
if [ -z "$prog" ]; then
  for a in "$@"; do case "$a" in claude|pi|codex|omp) prog=$a; break;; esac; done
fi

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
    echo "$cname" >> $F/explainer-names
    echo 0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef
    exit 0
  fi
  echo "SYNC $*" >> $F/explainer.log
  printf '%s\n' '{"type":"system","subtype":"init"}' '{"type":"result","subtype":"success"}'
  exit 0
fi

# A rig container: the validator, a one-session seat or one node of a graph seat, by its key.
[ -n "$key" ] && [ -n "$ws" ] || exit 4
case "$key" in key-validator) role=validator;; *) role=solver;; esac
case "$prog" in claude) h=claude-code;; *) h=$prog;; esac
echo "RIG $key $role" >> $F/rigs.log
n=$(grep -c "^RIG $key " $F/rigs.log)
C=$F/c/$key.$n
mkdir -p $C/snap
cat > $C/stdin
printf '%s\n' "$@" > $C/argv
printf '%s\n%s\n' "$h" "$model" > $C/who
echo "START $key $n" >> $F/events
[ -n "$layers" ] && [ -f "$layers/append-system-prompt.md" ] && cp "$layers/append-system-prompt.md" $C/append
(cd "$ws" && find . -path ./target -prune -o -type f -print | sed 's|^\./||' | LC_ALL=C sort) > $C/files
cp -R "$ws/." $C/snap/ 2>/dev/null; rm -rf $C/snap/target
if ! grep -q "Double the number" "$pz/puzzle.md" 2>/dev/null; then echo "NOPUZZLE $key" >> $F/rigs.log; exit 3; fi
if [ -f "$F/node.$key.$n.sh" ]; then
  WS="$ws" F="$F" sh "$F/node.$key.$n.sh"
elif [ "$role" = validator ]; then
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
  { echo '#!/bin/sh'; if [ -f "$F/sol.$key" ]; then cat "$F/sol.$key"; else echo 'read n < input.txt; echo $((n * 2))'; fi; } > "$ws/solution.sh"
  chmod +x "$ws/solution.sh"
fi
if [ -f "$F/stream.$key.$n" ]; then
  cat "$F/stream.$key.$n"
else
  case "$h" in
    pi|omp)
      printf '%s\n' '{"type":"turn_start"}' \
        '{"type":"tool_execution_start","toolCallId":"t1","toolName":"bash","args":{"command":"ls"}}' \
        '{"type":"tool_execution_end","toolCallId":"t1","toolName":"bash","result":{"content":[]},"isError":false}' \
        '{"type":"message_end","message":{"role":"assistant","content":[],"usage":{"input":5,"output":5,"cacheRead":0,"cacheWrite":0}}}' \
        '{"type":"turn_end"}';;
    codex)
      printf '%s\n' '{"type":"turn.started"}' \
        '{"type":"item.started","item":{"id":"i1","type":"command_execution","command":"ls","status":"in_progress"}}' \
        '{"type":"item.completed","item":{"id":"i1","type":"command_execution","command":"ls","aggregated_output":"","exit_code":0,"status":"completed"}}' \
        '{"type":"turn.completed","usage":{"input_tokens":5,"cached_input_tokens":0,"output_tokens":5}}';;
    *)
      printf '%s\n' '{"type":"system","subtype":"init"}' \
        '{"type":"assistant","message":{"id":"m1","content":[{"type":"tool_use","id":"t1","name":"Bash","input":{"command":"ls"}}],"usage":{"input_tokens":5,"output_tokens":5}}}' \
        '{"type":"result","subtype":"success"}';;
  esac
fi
if [ -f "$F/bigtokens.$key.$n" ]; then
  printf '%s\n' '{"type":"assistant","message":{"id":"m9","content":[],"usage":{"input_tokens":5000000,"output_tokens":1}}}'
fi
if [ -f "$F/hang.$key.$n" ]; then exec sleep 120; fi
echo "END $key $n" >> $F/events
exit 0
"##;

pub const DEFAULT_PLAN: &str = "---\nprinciple: doubling\ncategory: number theory\n---\n\n# Plan\n\nDouble the number.\n";

// ---- the world --------------------------------------------------------------------------------

pub struct World {
    pub root: PathBuf,
    pub fake: PathBuf,
    pub home: PathBuf,
    pub af: PathBuf,
    pub remotes: PathBuf,
    seeded: Vec<(String, u64, usize)>,
}

pub fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..").canonicalize().unwrap()
}

pub fn git(dir: &Path, args: &[&str]) -> String {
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
    serde_json::Value::String(s.to_string()).to_string()
}

fn script(path: &Path, text: &str, f: &Path, remotes: &Path) {
    let text = text.replace("__F__", &f.display().to_string()).replace("__REMOTES__", &remotes.display().to_string());
    fs::write(path, text).unwrap();
    fs::set_permissions(path, fs::Permissions::from_mode(0o755)).unwrap();
}

/// A fresh, empty directory under the system's temp directory.
pub fn temp_dir(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("b78-{}-{}-{name}", std::process::id(), N.fetch_add(1, Ordering::SeqCst)));
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(&d).unwrap();
    d
}

impl World {
    /// A world whose `config/rigs.toml` is `rigs_toml`, with the prompt fixtures in place and a
    /// proxy key for the validator, the explainer and each of lines A to G.
    pub fn new(name: &str, rigs_toml: &str) -> World {
        let root = temp_dir(name);
        let (fake, home, af, remotes) = (root.join("fake"), root.join("home"), root.join("af"), root.join("remotes"));
        for d in [
            &fake,
            &home,
            &af,
            &remotes,
            &fake.join("bin"),
            &fake.join("gh"),
            &home.join(".config/agent-factory"),
            &af.join("config/graphs"),
        ] {
            fs::create_dir_all(d).unwrap();
        }
        script(&fake.join("bin/gh"), FAKE_GH, &fake, &remotes);
        script(&fake.join("bin/docker"), FAKE_DOCKER, &fake, &remotes);
        fs::write(af.join("config/rigs.toml"), rigs_toml).unwrap();
        fs::copy(repo_root().join("config/litellm.yaml"), af.join("config/litellm.yaml")).unwrap();
        write_prompts(&af.join("prompts"));
        fs::write(fake.join("plan.default"), DEFAULT_PLAN).unwrap();

        for (name, file, text) in [(DATA, "2026/day-05/input.txt", "21\n"), (FACTORY, "config/rigs.toml", rigs_toml)] {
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
        let mut env = String::from("LITELLM_KEY_VALIDATOR=key-validator\nLITELLM_KEY_EXPLAINER=key-explainer\n");
        for l in ["a", "b", "c", "d", "e", "f", "g"] {
            env.push_str(&format!("LITELLM_KEY_RIG_{}=key-rig-{l}\n", l.to_uppercase()));
        }
        fs::write(home.join(".config/agent-factory/env"), env).unwrap();
        let w = World { root, fake, home, af, remotes, seeded: vec![] };
        for repo in [DATA, FACTORY] {
            fs::create_dir_all(w.fake.join("gh").join(repo)).unwrap();
        }
        w
    }

    /// Writes `config/graphs/<name>.toml`.
    pub fn graph(&self, name: &str, text: &str) {
        fs::write(self.graph_path(name), text).unwrap();
    }

    pub fn graph_path(&self, name: &str) -> PathBuf {
        self.af.join("config/graphs").join(format!("{name}.toml"))
    }

    pub fn issue_dir(&self, repo: &str, n: u64) -> PathBuf {
        self.fake.join("gh").join(repo).join(n.to_string())
    }

    pub fn add_issue(&mut self, repo: &str, n: u64, author: &str, state: &str, labels: &str, title: &str, body: &str) {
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

    /// Every comment on one data issue, oldest first, as (author, body).
    pub fn comments_on(&self, issue: u64) -> Vec<(String, String)> {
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

    /// The result comments the program posted on one data issue.
    pub fn new_results_on(&self, issue: u64) -> Vec<ResultComment> {
        let seeded = self.seeded.iter().find(|s| s.0 == DATA && s.1 == issue).map_or(0, |s| s.2);
        self.comments_on(issue).into_iter().skip(seeded).filter_map(|(a, b)| ResultComment::parse(&a, &b).ok()).collect()
    }

    /// A file the fakes wrote under `$F`, or empty.
    pub fn log(&self, name: &str) -> String {
        fs::read_to_string(self.fake.join(name)).unwrap_or_default()
    }

    /// The controller's own log, `$AF_HOME/logs/controller.log`.
    pub fn controller_log(&self) -> String {
        fs::read_to_string(self.af.join("logs/controller.log")).unwrap_or_default()
    }

    /// Runs one pass of the controller from `$AF_HOME`, with `extra` in its environment.
    pub fn run(&self, extra: &[(&str, &str)]) -> std::process::Output {
        let orig = std::env::var("PATH").unwrap_or_default();
        let out = self.root.join("controller.out");
        let err = self.root.join("controller.err");
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_controller"));
        cmd.current_dir(&self.af)
            .env_clear()
            .env("PATH", format!("{}:{orig}", self.fake.join("bin").display()))
            .env("HOME", &self.home)
            .env("AF_HOME", &self.af)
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
        std::process::Output { status, stdout: fs::read(&out).unwrap_or_default(), stderr: fs::read(&err).unwrap_or_default() }
    }

    pub fn run_ok(&self, extra: &[(&str, &str)]) {
        let out = self.run(extra);
        assert!(
            out.status.success(),
            "controller failed: {:?}\nstderr: {}\nlog: {}",
            out.status,
            String::from_utf8_lossy(&out.stderr),
            self.controller_log()
        );
    }

    pub fn data_bare(&self) -> PathBuf {
        self.remotes.join(format!("{DATA}.git"))
    }
}

// ---- issues and suites ------------------------------------------------------------------------

fn puzzle_body(part: u8) -> String {
    PuzzleIssue {
        day: 5,
        part,
        input: "2026/day-05/input.txt".into(),
        url: "https://adventofcode.com/2026/day/5".into(),
        text: PUZZLE_TEXT.into(),
    }
    .render()
}

/// A day 5 issue from hasami, open or closed, with `labels`.
pub fn issue(w: &mut World, number: u64, part: u8, state: &str, labels: &str) {
    w.add_issue(DATA, number, HASAMI, state, labels, &format!("Day 5, part {part}"), &puzzle_body(part));
}

/// An open live issue for day 5 `part`.
pub fn live_issue(w: &mut World, number: u64, part: u8) {
    issue(w, number, part, "OPEN", &format!("puzzle day-05 part-{part}"));
}

/// The labels of a rerun of day 5 `part` limited to `rigs` (B-56).
pub fn rerun_labels(part: u8, rigs: &[&str]) -> String {
    let mut labels = format!("puzzle day-05 part-{part} rerun");
    for r in rigs {
        labels.push_str(&format!(" rig:{r}"));
    }
    labels
}

/// An open rerun of day 5 `part` limited to `rigs`.
pub fn rerun_issue(w: &mut World, number: u64, part: u8, rigs: &[&str]) {
    issue(w, number, part, "OPEN", &rerun_labels(part, rigs));
}

/// Doubling: 4 gives 8 and 10 gives 20. The real input is 21, so the answer is 42.
pub const GOOD_SUITE: [(&str, &str, &str); 2] = [("01", "4\n", "8\n"), ("02", "10\n", "20\n")];

/// The suite of an earlier run of day 5 `part`, issue `n`, with its marker, which a rerun
/// limited to named rigs takes (B-56).
pub fn earlier_suite(w: &World, part: u8, n: u64, pairs: &[(&str, &str, &str)]) {
    let d = w.af.join("suites").join(format!("day-05-part-{part}-i{n}"));
    fs::create_dir_all(&d).unwrap();
    for (name, input, expected) in pairs {
        fs::write(d.join(format!("{name}.input")), input).unwrap();
        fs::write(d.join(format!("{name}.expected")), expected).unwrap();
    }
    fs::write(d.join(".validated"), "").unwrap();
}

/// What the validator writes into `suite/`: complete pairs, or nothing.
pub fn validator_writes(w: &World, pairs: &[(&str, &str, &str)]) {
    let d = w.fake.join("suite");
    fs::create_dir_all(&d).unwrap();
    for (name, input, expected) in pairs {
        fs::write(d.join(format!("{name}.input")), input).unwrap();
        fs::write(d.join(format!("{name}.expected")), expected).unwrap();
    }
}

/// A world running `graph` as line B's graph (rig-c a one-session line), on a rerun of day 5 part
/// 1 as issue 12 limited to line B, whose suite comes from issue 9's: no validator, no explainer,
/// and an answer that passes the suite goes to the gate on its own.
pub fn graph_rerun(name: &str, graph: &str) -> World {
    let mut w = World::new(name, RIGS_B_GRAPH);
    w.graph("b", graph);
    rerun_issue(&mut w, 12, 1, &["rig-b"]);
    earlier_suite(&w, 1, 9, &GOOD_SUITE);
    w
}

/// A round's work directory is named by the second it starts in, so passes are a second apart.
pub fn next_second() {
    std::thread::sleep(Duration::from_millis(1100));
}

// ---- what each container did ------------------------------------------------------------------

/// One rig container, as the fake `docker` saw it.
pub struct Seen {
    /// Its number among its key's containers, from 1.
    pub n: usize,
    pub harness: String,
    pub model: String,
    pub stdin: String,
    pub argv: String,
    /// The file mounted at `/layers/append-system-prompt.md`, or empty.
    pub append: String,
    /// The workspace's files when it started, `target/` aside.
    pub files: Vec<String>,
    dir: PathBuf,
}

impl Seen {
    /// A file of the workspace as the container found it.
    pub fn file(&self, rel: &str) -> Option<String> {
        fs::read_to_string(self.dir.join("snap").join(rel)).ok()
    }

    /// Everything the harness was given besides its prompt: its arguments and its appended file.
    pub fn channel(&self) -> String {
        format!("{}\n{}", self.argv, self.append)
    }

    pub fn who(&self) -> (String, String) {
        (self.harness.clone(), self.model.clone())
    }
}

/// Every container started on `rig`'s proxy key, in order.
pub fn seen(w: &World, rig: &str) -> Vec<Seen> {
    let mut out = Vec::new();
    for n in 1.. {
        let dir = w.fake.join("c").join(format!("key-{rig}.{n}"));
        if !dir.is_dir() {
            break;
        }
        let read = |f: &str| fs::read_to_string(dir.join(f)).unwrap_or_default();
        let who = read("who");
        let mut lines = who.lines();
        let harness = lines.next().unwrap_or_default().to_string();
        let model = lines.next().unwrap_or_default().to_string();
        out.push(Seen {
            n,
            harness,
            model,
            stdin: read("stdin"),
            argv: read("argv"),
            append: read("append"),
            files: read("files").lines().map(String::from).collect(),
            dir,
        });
    }
    out
}

/// The (harness, model) of each container started on `rig`'s key, in order.
pub fn sequence(w: &World, rig: &str) -> Vec<(String, String)> {
    seen(w, rig).iter().map(Seen::who).collect()
}

pub fn pairs(list: &[(&str, &str)]) -> Vec<(String, String)> {
    list.iter().map(|(h, m)| (h.to_string(), m.to_string())).collect()
}

pub fn events(w: &World) -> Vec<String> {
    w.log("events").lines().map(String::from).collect()
}

/// Where `line` first appears among the events.
pub fn at(ev: &[String], line: &str) -> usize {
    ev.iter().position(|e| e == line).unwrap_or_else(|| panic!("no event {line:?} in {ev:?}"))
}

// ---- what each container does -----------------------------------------------------------------

static K: AtomicUsize = AtomicUsize::new(0);

/// The script container `n` of `rig` runs in its workspace in place of the default crate.
pub fn on_container(w: &World, rig: &str, n: usize, script: &str) {
    fs::write(w.fake.join(format!("node.key-{rig}.{n}.sh")), script).unwrap();
}

/// The stream container `n` of `rig` prints.
pub fn stream_of(w: &World, rig: &str, n: usize, stream: &str) {
    fs::write(w.fake.join(format!("stream.key-{rig}.{n}")), stream).unwrap();
}

/// Container `n` of `rig` sleeps, once its work is done and its stream printed, until stopped.
pub fn hang(w: &World, rig: &str, n: usize) {
    fs::write(w.fake.join(format!("hang.key-{rig}.{n}")), "").unwrap();
}

/// Container `n` of `rig` prints a usage over any small token budget.
pub fn bigtokens(w: &World, rig: &str, n: usize) {
    fs::write(w.fake.join(format!("bigtokens.key-{rig}.{n}")), "").unwrap();
}

/// A script line that writes `text` to `rel` in the workspace.
pub fn put(w: &World, rel: &str, text: &str) -> String {
    let src = w.fake.join(format!("put-{}", K.fetch_add(1, Ordering::SeqCst)));
    fs::write(&src, text).unwrap();
    format!("mkdir -p \"$(dirname \"$WS/{rel}\")\"; cp \"{}\" \"$WS/{rel}\"\n", src.display())
}

/// A script line that deletes `rel` from the workspace.
pub fn remove(rel: &str) -> String {
    format!("rm -f \"$WS/{rel}\"\n")
}

/// Script lines that write the crate, its binary the shell `body` run on `input.txt`.
pub fn crate_with(w: &World, body: &str) -> String {
    let mut s = String::from("[ -f \"$WS/Cargo.toml\" ] || printf '[workspace]\\nmembers = [\"day05\"]\\n' > \"$WS/Cargo.toml\"\n");
    s.push_str(&put(w, "day05/Cargo.toml", "[package]\nname = \"day05\"\nversion = \"0.1.0\"\nedition = \"2024\"\n"));
    s.push_str(&put(w, "day05/src/main.rs", "fn main() {}\n"));
    s.push_str(&put(w, "solution.sh", &format!("#!/bin/sh\n{body}\n")));
    s.push_str("chmod +x \"$WS/solution.sh\"\n");
    s
}

/// Right on every input.
pub const DOUBLE: &str = "read n < input.txt; echo $((n * 2))";
/// Wrong on every input.
pub const WRONG: &str = "echo 7";

// ---- streams in each harness's format ---------------------------------------------------------

/// A pi stream of one turn with `tools` tool calls and the usage given.
pub fn pi_stream(input: u64, output: u64, tools: usize) -> String {
    let mut s = String::from("{\"type\":\"turn_start\"}\n");
    for i in 0..tools {
        s.push_str(&format!(
            "{{\"type\":\"tool_execution_start\",\"toolCallId\":\"p{i}\",\"toolName\":\"bash\",\"args\":{{\"command\":\"ls\"}}}}\n{{\"type\":\"tool_execution_end\",\"toolCallId\":\"p{i}\",\"toolName\":\"bash\",\"result\":{{\"content\":[]}},\"isError\":false}}\n"
        ));
    }
    s.push_str(&format!(
        "{{\"type\":\"message_end\",\"message\":{{\"role\":\"assistant\",\"content\":[{{\"type\":\"text\",\"text\":\"done\"}}],\"usage\":{{\"input\":{input},\"output\":{output},\"cacheRead\":0,\"cacheWrite\":0}}}}}}\n{{\"type\":\"turn_end\"}}\n"
    ));
    s
}

/// A Claude Code stream of one message with `tools` tool calls and the usage given.
pub fn claude_stream(input: u64, output: u64, tools: usize) -> String {
    let blocks: Vec<String> = (0..tools)
        .map(|i| format!("{{\"type\":\"tool_use\",\"id\":\"c{i}\",\"name\":\"Bash\",\"input\":{{\"command\":\"ls\"}}}}"))
        .collect();
    format!(
        "{{\"type\":\"system\",\"subtype\":\"init\"}}\n{{\"type\":\"assistant\",\"message\":{{\"id\":\"msg1\",\"content\":[{}],\"usage\":{{\"input_tokens\":{input},\"output_tokens\":{output}}}}}}}\n{{\"type\":\"result\",\"subtype\":\"success\",\"usage\":{{\"input_tokens\":{input},\"output_tokens\":{output}}}}}\n",
        blocks.join(",")
    )
}

/// A Codex stream of one turn with `tools` commands and the usage given.
pub fn codex_stream(input: u64, output: u64, tools: usize) -> String {
    let mut s = String::from("{\"type\":\"turn.started\"}\n");
    for i in 0..tools {
        s.push_str(&format!(
            "{{\"type\":\"item.started\",\"item\":{{\"id\":\"x{i}\",\"type\":\"command_execution\",\"command\":\"ls\",\"status\":\"in_progress\"}}}}\n{{\"type\":\"item.completed\",\"item\":{{\"id\":\"x{i}\",\"type\":\"command_execution\",\"command\":\"ls\",\"aggregated_output\":\"\",\"exit_code\":0,\"status\":\"completed\"}}}}\n"
        ));
    }
    s.push_str(&format!(
        "{{\"type\":\"turn.completed\",\"usage\":{{\"input_tokens\":{input},\"cached_input_tokens\":0,\"output_tokens\":{output}}}}}\n"
    ));
    s
}

// ---- the record and the thread ----------------------------------------------------------------

fn rows_of(text: &str) -> Vec<serde_json::Value> {
    text.lines().filter(|l| !l.trim().is_empty()).map(|l| serde_json::from_str(l).expect("a row is JSON")).collect()
}

/// The rows on `$AF_HOME/records/puzzle.jsonl`.
pub fn puzzle_rows(w: &World) -> Vec<serde_json::Value> {
    rows_of(&fs::read_to_string(w.af.join("records/puzzle.jsonl")).unwrap_or_default())
}

/// The newest solver row of `rig`.
pub fn row_of(w: &World, rig: &str) -> serde_json::Value {
    puzzle_rows(w)
        .into_iter()
        .rev()
        .find(|r| r["rig"] == rig && r["role"] == "solver")
        .unwrap_or_else(|| panic!("no solver row of {rig}: {:?}\n{}", puzzle_rows(w), w.controller_log()))
}

pub fn verdict(row: &serde_json::Value) -> String {
    row["verdict"].as_str().unwrap_or_default().to_string()
}

/// The lines commented on issue `n`, sorted.
pub fn commented_rigs(w: &World, n: u64) -> Vec<String> {
    let mut v: Vec<String> = w.new_results_on(n).iter().map(|r| r.rig.clone()).collect();
    v.sort();
    v
}

// ---- the data repo ----------------------------------------------------------------------------

pub fn clone_of(w: &World) -> PathBuf {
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

/// Commits `files` on the data repo's `main`.
pub fn seed_main(w: &World, files: &[(&str, &str)]) {
    let d = clone_of(w);
    write_files(&d, files);
    git(&d, &["add", "-A"]);
    git(&d, &["commit", "-q", "-m", "seed main"]);
    git(&d, &["push", "-q", "origin", "HEAD:main"]);
}

/// Pushes a branch of the data repo, from `main`, holding `files`, which `main` may hold already.
pub fn seed_branch(w: &World, branch: &str, files: &[(&str, &str)]) {
    let d = clone_of(w);
    git(&d, &["checkout", "-q", "-b", branch, "origin/main"]);
    write_files(&d, files);
    git(&d, &["add", "-A"]);
    git(&d, &["commit", "-q", "--allow-empty", "-m", &format!("seed {branch}")]);
    git(&d, &["push", "-q", "origin", &format!("{branch}:refs/heads/{branch}")]);
}

/// The files of a line's day 5 part 1 crate at its crate path, with `part1.rs` saying `tag`.
pub fn part1_crate(rig: &str, tag: &str) -> Vec<(String, String)> {
    let c = format!("2026/rigs/{rig}/day-05");
    vec![
        (format!("{c}/Cargo.toml"), "[workspace]\nmembers = [\"day05\"]\n".into()),
        (format!("{c}/day05/Cargo.toml"), "[package]\nname = \"day05\"\nversion = \"0.1.0\"\nedition = \"2024\"\n".into()),
        (format!("{c}/day05/src/main.rs"), "fn main() {}\n".into()),
        (format!("{c}/day05/src/part1.rs"), format!("// {rig} part 1 {tag}\n")),
    ]
}

pub fn as_refs(files: &[(String, String)]) -> Vec<(&str, &str)> {
    files.iter().map(|(p, t)| (p.as_str(), t.as_str())).collect()
}
