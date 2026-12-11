//! Shared by the B-84 acceptance tests that run the controller's pass (b84_pass.rs and
//! b84_consumers.rs; docs/line-backlogs.md 2.7, 2.8 and 2.12, and section 5's B-84).
//!
//! # The world
//!
//! B-78's world (tests/b78_common), reached through B-83's common module (tests/b83_common): the
//! real `controller` binary runs one pass from `$AF_HOME` against a fake `gh` holding the data
//! repo's issues, real git remotes for the data repo, and a fake `docker`. This module adds:
//!
//! * [`RIGS`] as `$AF_HOME/config/rigs.toml`: lines C and D, one pi session each on dev, and line
//!   G, omp on BladeRunner14 with `runner = "line"`. [`RIGS_ON_THE_PASS`] is the same without the
//!   `runner` key, for the control that shows this world can seat line G.
//! * The factory checkout at `$AF_HOME/agent-factory`, where dev keeps it (`~/af/agent-factory`,
//!   which the deploy pulls): a git repository with B-83's two commits, C1 (variant `one`) and C2
//!   (variant `two`, HEAD), and a dirty working tree, each commit's `config/rigs.toml` being the
//!   world's rigs. The pass renders a line's items from this checkout's HEAD.
//! * `docker` replaced by [`FAKE_DOCKER`], B-78's with one change: cargo in the toolchain container
//!   builds the solver script at the workspace's root, `solution.sh`, or else at
//!   `day05/src/solution.sh`, so a crate copied with only its manifests, `src/` and `PLAN.md`
//!   builds too. `$F/cargo.log` gets a `CARGO` line for each cargo run.
//! * A fake `ssh` that logs each call to `$F/ssh.log` and fails as an unreachable host does, and
//!   `AF_REMOTE_KEY` and `AF_REMOTE_HOST` in the env file: a seat of line G that the pass started
//!   shows in `ssh.log`.
//! * Line G's directory, `$AF_HOME/lines/G/`, which [`Floor::render`] and [`Floor::push`] fill with
//!   items rendered by B-83's `render_item` from the checkout's HEAD, and [`Floor::ended`] with what
//!   `af-line` leaves for an ended item (below), written through the runner's handle.
//!
//! # What `af-line` leaves for an ended item of line G (B-82)
//!
//! ```text
//! lines/G/runs/<id>/layers.json        the item's layers' hashes, by name
//! lines/G/runs/<id>/G1/prompt.md       the node's prompt
//! lines/G/runs/<id>/G1/stream.jsonl    the node's omp stream, OMP_STREAM: 10 tokens in, 5 out
//! lines/G/runs/<id>/G1/stderr.log
//! lines/G/runs/<id>/G1/remote.json     the laptop's facts (B-55)
//! lines/G/runs/<id>/crate/             the workspace: Cargo.toml, day05/Cargo.toml,
//!                                      day05/src/main.rs (which names the item),
//!                                      day05/src/solution.sh (the script the fake cargo builds
//!                                      into the binary), PLAN.md
//! lines/G/results/<id>.json            the result
//! ```
//!
//! An item that ended `no part 1` never ran, so it has a result and no run directory.
#![allow(dead_code)]

#[path = "../b83_common/mod.rs"]
pub mod b83;

use std::collections::BTreeMap;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;

use controller::render::{IssueFacts, RenderRequest, render_item};
use factory_core::line::{Control, Controller, End, Item, LineReader, LineResult, Op, Position, Runner};
use factory_core::{ResultComment, Verdict};
use serde_json::Value;

#[allow(unused_imports)]
pub use b83::b78::{
    DATA, DEFAULT_PLAN, DOUBLE, GOOD_SUITE, HASAMI, PUZZLE_TEXT, WRONG, World, commented_rigs, earlier_suite, git, issue,
    live_issue, puzzle_rows, rerun_issue, seen,
};
#[allow(unused_imports)]
pub use b83::{changed, files, filled, recipe, whole_template};

/// The consumers whose verdicts B-84 names, each a directory `verdicts/<name>/` under the line.
pub const CONSUMERS: [&str; 4] = ["record", "check", "push", "gate"];

/// Line G's model, as [`RIGS`] names it.
pub const MODEL_G: &str = "qwen3.6-35b-a3b-mtp";

/// When the world's items were added, their `added_at`.
pub const ADDED_AT: &str = "2026-12-11T09:00:00Z";

/// Lines C and D on the pass, and line G on its runner.
pub const RIGS: &str = "{
  rigs = {
    rig-c = { harness = \"pi\", model = \"coder\", provider = \"litellm\" },
    rig-d = { harness = \"pi\", model = \"coder\", provider = \"litellm\" },
    rig-g = { harness = \"omp\", model = \"qwen3.6-35b-a3b-mtp\", provider = \"llama\", host = \"bladerunner\", runner = \"line\" },
  },
}
";

/// [`RIGS`] with line G on the pass, as it was before B-84.
pub const RIGS_ON_THE_PASS: &str = "{
  rigs = {
    rig-c = { harness = \"pi\", model = \"coder\", provider = \"litellm\" },
    rig-d = { harness = \"pi\", model = \"coder\", provider = \"litellm\" },
    rig-g = { harness = \"omp\", model = \"qwen3.6-35b-a3b-mtp\", provider = \"llama\", host = \"bladerunner\" },
  },
}
";

/// The omp stream a run of line G leaves: one turn, 10 tokens in and 5 out.
pub const OMP_STREAM: [&str; 6] = [
    r#"{"type":"session","version":3,"id":"s-1","cwd":"/work"}"#,
    r#"{"type":"agent_start"}"#,
    r#"{"type":"turn_start"}"#,
    r#"{"type":"message_end","message":{"role":"assistant","content":[{"type":"text","text":"Writing the plan."}],"usage":{"input":10,"output":5,"cacheRead":0,"cacheWrite":0,"totalTokens":15}}}"#,
    r#"{"type":"turn_end"}"#,
    r#"{"type":"agent_end"}"#,
];

/// The laptop's facts for a run of line G (B-55's `remote.json`).
pub const REMOTE_JSON: &str = r#"{"host":"bladerunner","omp_version":"13.2.0","pi_version":null,"claude_code_version":null,"llama_image":"ghcr.io/ggml-org/llama.cpp@sha256:7f8c400f41fee1d7599f54a3a1a81d5b52043de14b4809ae6c10dac1e75ffd41","model_sha256":"1d02b164c09159c6edea3f9b18fe23c9d15a655dc9e9383df4c7aa39ed20591b","server":null,"container_wall_seconds":42.5,"dropout":null,"units":[]}"#;

/// An `ssh` to a laptop that does not answer: every call is logged and fails.
pub const FAKE_SSH: &str = r##"#!/bin/sh
echo "$*" >> __F__/ssh.log
echo "ssh: connect to host: Connection refused" >&2
exit 255
"##;

/// B-78's fake `docker` (tests/b78_common/mod.rs), with cargo building `day05/src/solution.sh` when
/// the workspace has no `solution.sh` at its root, and the cargo log naming the workspace.
pub const FAKE_DOCKER: &str = r##"#!/bin/sh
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

# Cargo in the toolchain container: the solver script at the root, or else in day05/src.
if [ -z "$key" ] && [ -n "$ws" ]; then
  echo "CARGO nonet=$nonet ws=$ws $*" >> $F/cargo.log
  case " $* " in
    *" build "*|*" run "*)
      s=$ws/solution.sh
      [ -f "$s" ] || s=$ws/day05/src/solution.sh
      [ -f "$s" ] || exit 101
      mkdir -p "$ws/target/release"
      cp "$s" "$ws/target/release/day05"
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
echo "END $key $n" >> $F/events
exit 0
"##;

fn install(path: &Path, text: &str, w: &World) {
    let text = text.replace("__F__", &w.fake.display().to_string()).replace("__REMOTES__", &w.remotes.display().to_string());
    fs::write(path, text).unwrap();
    fs::set_permissions(path, fs::Permissions::from_mode(0o755)).unwrap();
}

/// A factory checkout at `dir`: B-83's commits C1 (`one`) and C2 (`two`, HEAD), each with `rigs` as
/// its `config/rigs.toml`, and a working tree whose recipe's plan part and omp user template say
/// `dirty`. Returns the full ids of C1 and C2.
fn factory_checkout(dir: &Path, rigs: &str) -> (String, String) {
    fs::create_dir_all(dir).unwrap();
    git(dir, &["init", "-q", "-b", "main"]);
    let mut ids = Vec::new();
    for v in ["one", "two"] {
        let mut t = b83::tree(v);
        t.insert("config/rigs.toml".to_string(), rigs.to_string());
        b83::write_tree(dir, &t);
        git(dir, &["add", "-A"]);
        git(dir, &["commit", "-q", "-m", v]);
        ids.push(git(dir, &["rev-parse", "HEAD"]));
    }
    fs::write(dir.join("prompts/recipe/plan.md"), "RECIPE-plan[dirty]\n").unwrap();
    fs::write(dir.join("prompts/user/omp.md"), "USER-omp-WHOLE[dirty] day {day} part {part} year {year}\n").unwrap();
    (ids[0].clone(), ids[1].clone())
}

/// The world of a B-84 pass: B-78's world on `rigs`, with the fakes and the factory checkout above.
pub struct Floor {
    pub w: World,
    /// `$AF_HOME/agent-factory`.
    pub checkout: PathBuf,
    /// The full ids of the checkout's commits; `c2` is HEAD.
    pub c1: String,
    pub c2: String,
}

pub fn floor(name: &str, rigs: &str) -> Floor {
    let w = World::new(name, rigs);
    install(&w.fake.join("bin/docker"), FAKE_DOCKER, &w);
    install(&w.fake.join("bin/ssh"), FAKE_SSH, &w);
    let env = w.home.join(".config/agent-factory/env");
    let mut text = fs::read_to_string(&env).unwrap();
    text.push_str("AF_REMOTE_KEY=/keys/af-remote-test\nAF_REMOTE_HOST=bladerunner14.test\n");
    fs::write(&env, text).unwrap();
    let checkout = w.af.join("agent-factory");
    let (c1, c2) = factory_checkout(&checkout, rigs);
    Floor { w, checkout, c1, c2 }
}

impl Floor {
    /// Line G's directory.
    pub fn line(&self) -> PathBuf {
        self.w.af.join("lines").join("G")
    }

    pub fn ctl(&self) -> Controller {
        Controller::open(&self.line()).unwrap()
    }

    pub fn reader(&self) -> LineReader {
        LineReader::open(&self.line()).unwrap()
    }

    /// Item `id` of line G for issue `issue`, day 5 `part`, rendered by `render_item` from the
    /// checkout's HEAD with the given mode, run, `after` and `start`, added by `fill:<mode>` at
    /// [`ADDED_AT`]. Its bundle is written; the item is not added.
    #[allow(clippy::too_many_arguments)]
    pub fn render(&self, id: &str, issue: u64, part: u8, mode: &str, run: u32, after: &str, start: &str) -> Item {
        let facts = IssueFacts {
            number: issue,
            year: 2026,
            day: 5,
            part,
            mode: mode.into(),
            text: PUZZLE_TEXT.into(),
            input: b"21\n".to_vec(),
            feedback: String::new(),
            run,
            round: 0,
            after: after.into(),
            start: start.into(),
        };
        let added_by = format!("fill:{mode}");
        let req = RenderRequest { checkout: &self.checkout, commit: "HEAD", id, facts: &facts, added_by: &added_by, added_at: ADDED_AT };
        render_item(&self.ctl(), &req).unwrap_or_else(|e| panic!("item {id} renders: {e}"))
    }

    /// Appends `item` at the back of line G's backlog.
    pub fn push(&self, item: &Item) {
        self.ctl().append(&Op::Add { item: item.clone(), position: Position::Back }).unwrap();
    }

    /// The fill's item for a rerun's part: rendered and added at the back, run 1, a part 1 starting
    /// empty and a part 2 with no `after`.
    pub fn add(&self, id: &str, issue: u64, part: u8) -> Item {
        let start = if part == 1 { "empty" } else { "after" };
        let item = self.render(id, issue, part, "rerun", 1, "", start);
        self.push(&item);
        item
    }

    /// Pins line G's runner to `sha` in its `control.json`.
    pub fn pin_runner(&self, sha: &str) {
        self.ctl().write_control(&Control { pin: Some(sha.into()), ..Control::default() }).unwrap();
    }

    /// Writes, through the runner's handle, what `af-line` leaves for `item` that ended with the end
    /// text `end`: its run directory (none for `no part 1`), with a crate whose solver script runs
    /// the shell `solution` on `input.txt` when given, and then its result.
    pub fn ended(&self, item: &Item, end: &str, solution: Option<&str>) {
        let r = Runner::open(&self.line()).unwrap();
        let id = item.id.as_str();
        if end != "no part 1" {
            let put = |path: &str, bytes: &[u8]| r.write_run_file(id, path, bytes).unwrap();
            put("layers.json", serde_json::to_string_pretty(&item.pin.layers).unwrap().as_bytes());
            let prompt = fs::read(self.line().join(&item.bundle).join("nodes/G1/prompt.md")).unwrap_or_default();
            put("G1/prompt.md", &prompt);
            put("G1/stream.jsonl", (OMP_STREAM.join("\n") + "\n").as_bytes());
            put("G1/stderr.log", b"");
            put("G1/remote.json", REMOTE_JSON.as_bytes());
            if let Some(body) = solution {
                for (path, text) in crate_files(id, body) {
                    put(&format!("crate/{path}"), text.as_bytes());
                }
            }
        }
        let end: End = serde_json::from_value(Value::String(end.into())).unwrap();
        r.write_result(&LineResult { item: id.into(), end, tokens: 15, seconds: 42, detail: String::new() }).unwrap();
    }

    /// Every item line G's log adds, in the log's order.
    pub fn adds(&self) -> Vec<Item> {
        self.reader()
            .ops()
            .unwrap()
            .into_iter()
            .filter_map(|o| match o {
                Op::Add { item, .. } => Some(item),
                _ => None,
            })
            .collect()
    }

    /// The items line G's log adds for `issue`, in the log's order.
    pub fn adds_for(&self, issue: u64) -> Vec<Item> {
        self.adds().into_iter().filter(|i| i.issue == issue).collect()
    }

    /// What the controller said, for a failing assertion's message.
    pub fn said(&self) -> String {
        format!(
            "controller log:\n{}\ncontroller stderr:\n{}",
            self.w.controller_log(),
            fs::read_to_string(self.w.root.join("controller.err")).unwrap_or_default()
        )
    }
}

/// A crate of line G's item `id` whose binary runs the shell `body` on `input.txt`.
pub fn crate_files(id: &str, body: &str) -> Vec<(String, String)> {
    vec![
        ("Cargo.toml".into(), "[workspace]\nmembers = [\"day05\"]\n".into()),
        ("day05/Cargo.toml".into(), "[package]\nname = \"day05\"\nversion = \"0.1.0\"\nedition = \"2024\"\n".into()),
        ("day05/src/main.rs".into(), format!("// line G's crate of {id}\nfn main() {{}}\n")),
        ("day05/src/solution.sh".into(), format!("#!/bin/sh\n{body}\n")),
        ("PLAN.md".into(), DEFAULT_PLAN.into()),
    ]
}

// ---- the record ---------------------------------------------------------------------------------

/// The rows of `records/puzzle.jsonl` of line G's rig.
pub fn g_rows(w: &World) -> Vec<Value> {
    puzzle_rows(w).into_iter().filter(|r| r["rig"] == "rig-g").collect()
}

/// The rows of `records/puzzle.jsonl` for item `id`.
pub fn item_rows(w: &World, id: &str) -> Vec<Value> {
    puzzle_rows(w).into_iter().filter(|r| r["item"] == id).collect()
}

/// The one row for item `id`.
pub fn item_row(f: &Floor, id: &str) -> Value {
    let rows = item_rows(&f.w, id);
    assert_eq!(rows.len(), 1, "one row for {id}: {rows:?}\n{}", f.said());
    rows[0].clone()
}

pub fn verdict(row: &Value) -> String {
    row["verdict"].as_str().unwrap_or_default().to_string()
}

pub fn rows_in(text: &str) -> Vec<Value> {
    text.lines().filter(|l| !l.trim().is_empty()).map(|l| serde_json::from_str(l).expect("a row is JSON")).collect()
}

// ---- the thread ---------------------------------------------------------------------------------

/// The result comments of line G's rig on `issue`.
pub fn g_comments(w: &World, issue: u64) -> Vec<ResultComment> {
    w.new_results_on(issue).into_iter().filter(|r| r.rig == "rig-g").collect()
}

/// Adds a comment by `author` to data issue `issue`, as the fake `gh` keeps one.
pub fn comment(w: &World, issue: u64, author: &str, body: &str) {
    let d = w.issue_dir(DATA, issue);
    let flat = fs::read_to_string(d.join("flat")).unwrap_or_default();
    let nest = fs::read_to_string(d.join("nest")).unwrap_or_default();
    let id = flat.lines().count() + 1;
    let j = Value::String(body.into()).to_string();
    fs::write(d.join("flat"), format!("{flat}{{\"id\":{id},\"author\":\"{author}\",\"body\":{j}}}\n")).unwrap();
    fs::write(
        d.join("nest"),
        format!("{nest}{{\"id\":{id},\"author\":{{\"login\":\"{author}\"}},\"user\":{{\"login\":\"{author}\"}},\"body\":{j}}}\n"),
    )
    .unwrap();
    fs::write(d.join(format!("raw.{id}")), body).unwrap();
    fs::write(d.join(format!("author.{id}")), format!("{author}\n")).unwrap();
}

/// hasami's gate accepts the result `rc` on `issue`.
pub fn accept(w: &World, issue: u64, rc: &ResultComment) {
    let v = Verdict { commit: rc.commit.clone(), answer: rc.answer.clone(), result: "accepted".into(), wait_seconds: None };
    comment(w, issue, HASAMI, &v.render());
}

/// The gate closes data issue `issue`.
pub fn close(w: &World, issue: u64) {
    let d = w.issue_dir(DATA, issue);
    let head = fs::read_to_string(d.join("head")).unwrap().replace("\"state\":\"OPEN\"", "\"state\":\"CLOSED\"");
    fs::write(d.join("head"), head).unwrap();
    fs::write(d.join("state"), "CLOSED").unwrap();
}

// ---- the data repo ------------------------------------------------------------------------------

/// Line G's solve branch for day 5 `part` on `issue`, run `run`.
pub fn branch(part: u8, issue: u64, run: u32) -> String {
    controller::solve_branch(5, part, "rig-g", issue, run)
}

/// git in the data repo's bare remote: what it printed, or `None` when it failed.
pub fn bare(w: &World, args: &[&str]) -> Option<String> {
    let out = Command::new("git").current_dir(w.data_bare()).args(args).env("GIT_CONFIG_GLOBAL", "/dev/null").output().unwrap();
    out.status.success().then(|| String::from_utf8_lossy(&out.stdout).into_owned())
}

/// The tip of `branch`, or `None` when the branch is not there.
pub fn tip(w: &World, branch: &str) -> Option<String> {
    bare(w, &["rev-parse", "--verify", "-q", &format!("refs/heads/{branch}")]).map(|s| s.trim().to_string())
}

/// Every file on `branch`.
pub fn branch_files(w: &World, branch: &str) -> Vec<String> {
    bare(w, &["ls-tree", "-r", "--name-only", &format!("refs/heads/{branch}")]).unwrap_or_default().lines().map(String::from).collect()
}

pub fn branch_file(w: &World, branch: &str, path: &str) -> Option<String> {
    bare(w, &["show", &format!("refs/heads/{branch}:{path}")])
}

pub fn main_file(w: &World, path: &str) -> Option<String> {
    bare(w, &["show", &format!("refs/heads/main:{path}")])
}

/// Whether `branch` is merged into `main`.
pub fn on_main(w: &World, branch: &str) -> bool {
    Command::new("git")
        .current_dir(w.data_bare())
        .args(["merge-base", "--is-ancestor", &format!("refs/heads/{branch}"), "refs/heads/main"])
        .status()
        .unwrap()
        .success()
}

/// Every solve branch of line G's rig.
pub fn g_branches(w: &World) -> Vec<String> {
    bare(w, &["for-each-ref", "--format=%(refname:short)", "refs/heads/solve/"])
        .unwrap_or_default()
        .lines()
        .filter(|b| b.contains("-rig-g-"))
        .map(String::from)
        .collect()
}

// ---- the fakes ----------------------------------------------------------------------------------

/// The calls of `ssh`: a seat of line G the pass started.
pub fn ssh_calls(w: &World) -> Vec<String> {
    w.log("ssh.log").lines().map(String::from).collect()
}

/// The cargo runs in the toolchain container, each with its workspace.
pub fn cargo_runs(w: &World) -> Vec<String> {
    w.log("cargo.log").lines().map(String::from).collect()
}

/// The PRs the controller opened on the data repo.
pub fn pr_creates(w: &World) -> Vec<String> {
    w.log("pr.log").lines().filter(|l| l.starts_with("create")).map(String::from).collect()
}

/// Every file under `dir` and its bytes, by path relative to `dir`.
pub fn snapshot(dir: &Path) -> BTreeMap<String, Vec<u8>> {
    files(dir).into_iter().map(|f| (fs::read(dir.join(&f)).unwrap(), f)).map(|(b, f)| (f, b)).collect()
}
