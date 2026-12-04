#!/usr/bin/env bash
# seed/factory.sh: the stage 0 controller on dev.local (plan: Stage 0, built by hand).
# One pass per run; the af-seed-factory timer starts it a minute after the last pass ends. It takes
# the next build issue, runs the validator and then rig A in containers on af-rigs, checks that
# the acceptance tests fail on the base commit and the workspace passes after the work, pushes the
# branch and comments the result for hasami's gate. Scaffolding: B-05 replaces it, B-11 deletes it.
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
# shellcheck source=seed/lib.sh
. "$SCRIPT_DIR/lib.sh"
REPO="scottrfrancis/agent-factory"
AF="${AF_HOME:-$HOME/af}"
ENV_FILE="$HOME/.config/agent-factory/env"
BUILD_IMAGE="af-build:stage0"
TOOLCHAIN_IMAGE="af-toolchain:stage0"
VALIDATOR_MODEL="claude-sonnet-5-5"
SOLVER_MODEL="claude-opus-5-5"
SMALL_MODEL="claude-haiku-5-5"
VALIDATOR_BUDGET_USD=5
SOLVER_BUDGET_USD=12
RIG_TIMEOUT_S=2700
PROXY="http://127.0.0.1:4400"
TEST_PATH_RE='^crates/[a-z0-9-]+/tests/[A-Za-z0-9_-]+\.rs$'
MERGED_TEST_RE='^crates/[^/]+/tests/'
TEST_EDIT_EXCEPTION=B-15

mkdir -p "$AF/logs" "$AF/work" "$AF/records" "$AF/tmp"
log() { printf '%s %s\n' "$(date -u +%FT%TZ)" "$*" >> "$AF/logs/factory.log"; }

exec 9>"$AF/seed-factory.lock"
flock -n 9 || exit 0
[ -e "$AF/STOP" ] && exit 0

cleanup() {  # the lock makes this the only pass, so every rig env file left behind is ours
  rm -f "$AF"/tmp/rig-env.* 2> /dev/null || true
  popd > /dev/null 2>&1 || true
}
trap cleanup EXIT

# shellcheck source=/dev/null
. "$ENV_FILE"

action="" id="" issue="" title="" spec="" attempt="" verdict="" reason=""
issues_json="$(gh issue list --repo "$REPO" --label build --state all --limit 200 \
  --json number,title,body,state,author,comments)"
eval "$(printf '%s' "$issues_json" | python3 -I "$SCRIPT_DIR/state.py" factory)"
case "$action" in
  idle|wait) exit 0 ;;
  stop) log "line stop on $id: $reason"; touch "$AF/STOP"; exit 0 ;;
  run) ;;
  *) log "unexpected action '$action'"; exit 1 ;;
esac

ts="$(date -u +%Y%m%dT%H%M%SZ)"
RUN="$AF/records/$id-$attempt-$ts"
WS="$AF/work/$id-$attempt-$ts"
mkdir -p "$RUN"
log "$id attempt $attempt: start (issue #$issue)"

fail() {
  log "$id attempt $attempt: $*"
  printf '%s\n' "$*" > "$RUN/failed"
  local n_file="$AF/records/$id.local-failures" n
  n=$(( $(cat "$n_file" 2>/dev/null || echo 0) + 1 ))
  echo "$n" > "$n_file"
  if [ "$n" -ge 3 ]; then touch "$AF/STOP"; log "line stop: three local failures on $id"; fi
  exit 1
}

key_spend() {  # a proxy key's spend to date, read with the key itself
  printf 'header = "Authorization: Bearer %s"\n' "$1" \
    | curl -s -m 10 -K - "$PROXY/key/info" \
    | python3 -I -c 'import json,sys; print(json.load(sys.stdin)["info"]["spend"])' 2>/dev/null || echo "null"
}

run_rig() {  # role key model budget prompt
  local role=$1 key=$2 model=$3 budget=$4 prompt=$5 envf rc=0
  envf="$(mktemp "$AF/tmp/rig-env.XXXXXX")"
  printf 'ANTHROPIC_BASE_URL=http://litellm:4000\nANTHROPIC_API_KEY=%s\nANTHROPIC_DEFAULT_HAIKU_MODEL=%s\nANTHROPIC_SMALL_FAST_MODEL=%s\n' \
    "$key" "$SMALL_MODEL" "$SMALL_MODEL" > "$envf"
  docker run --rm --name "af-$id-$attempt-$role" --network af-rigs --memory 8g --cpus 6 \
    --env-file "$envf" -v "$WS:/work" "$BUILD_IMAGE" \
    timeout "$RIG_TIMEOUT_S" claude -p "$prompt" --model "$model" --output-format json \
      --dangerously-skip-permissions --bare --max-budget-usd "$budget" \
    > "$RUN/$role.json" 2> "$RUN/$role.err" || rc=$?
  rm -f "$envf"
  log "$id attempt $attempt: $role exited $rc"
  return "$rc"
}

cargo_test() {  # the whole workspace, offline, with no network at all
  docker run --rm --network none --memory 8g -v "$WS:/work" "$TOOLCHAIN_IMAGE" \
    cargo test --offline --workspace -q >> "$RUN/cargo.log" 2>&1
}

git clone -q "git@github.com:$REPO.git" "$WS"
pushd "$WS" > /dev/null
base="$(git rev-parse HEAD)"
branch="build/$id-$attempt"
git switch -q -c "$branch"

if [ "$spec" = none ]; then
  spec_text="what the issue title describes: $title"
else
  spec_text="the section of docs/plan.md under the heading that the anchor ${spec#docs/plan.md} names"
fi
feedback=""
if [ -n "$verdict" ]; then
  feedback="hasami's gate rejected the previous attempt at this issue with the verdict '$verdict'. Re-read the spec and the acceptance tests before you start."
fi
spend_v0="$(key_spend "$LITELLM_KEY_VALIDATOR")"
spend_s0="$(key_spend "$LITELLM_KEY_RIG_A")"

validator_prompt="You are the validator for build issue $id ($title) in this repository. Read CLAUDE.md first. The spec is $spec_text. Write the acceptance tests for it and nothing else: Rust integration tests under crates/<crate>/tests/ for the crate this issue builds, even when that crate does not exist yet. Do not write implementation code, Cargo.toml files or any other file. The tests must fail now and pass once the spec is implemented, and they may use only the standard library and the crates CLAUDE.md allows. $feedback"
run_rig validator "$LITELLM_KEY_VALIDATOR" "$VALIDATOR_MODEL" "$VALIDATOR_BUDGET_USD" "$validator_prompt" \
  || fail "the validator run failed"

# Keep the acceptance tests and discard anything else the validator wrote.
git add -A
tests="$(git diff --cached --name-only --diff-filter=AM | grep -E "$TEST_PATH_RE" || true)"
git reset -q
[ -n "$tests" ] || fail "the validator wrote no acceptance tests"
# shellcheck disable=SC2086  # paths match TEST_PATH_RE, so they hold no spaces
git add -- $tests
git commit -q -m "test($id): acceptance tests"
git clean -fdq
git checkout -q -- .
tests_commit="$(git rev-parse HEAD)"

# shellcheck disable=SC2086  # paths match TEST_PATH_RE, so they hold no spaces
if tests_in_workspace "$WS" "$TOOLCHAIN_IMAGE" $tests && cargo_test; then
  fail "not red: the acceptance tests pass on the base commit"
fi
log "$id attempt $attempt: red on the base commit"

solver_prompt="You are rig A, the solver for build issue $id ($title) in this repository. Read CLAUDE.md first. Build $spec_text. The acceptance tests are $(printf '%s ' $tests)and you must not change them. If a test sits in a crate that does not exist yet, create that crate and add it to the workspace members. Write the code until cargo test --offline --workspace passes for the whole workspace, then stop. Leave your changes uncommitted in the working tree. $feedback"
run_rig solver "$LITELLM_KEY_RIG_A" "$SOLVER_MODEL" "$SOLVER_BUDGET_USD" "$solver_prompt" \
  || fail "the solver run failed"

# shellcheck disable=SC2086
git diff --quiet "$tests_commit" -- $tests || fail "the solver changed the acceptance tests"
if [ "$id" != "$TEST_EDIT_EXCEPTION" ] \
  && git diff --no-renames --diff-filter=MDT --name-only "$base" | grep -qE "$MERGED_TEST_RE"; then
  fail "the solver changed or deleted an earlier issue's acceptance tests"
fi
git add -A
git diff --cached --quiet && fail "the solver changed nothing"
git commit -q -m "feat($id): ${title#"$id: "}"
commit="$(git rev-parse HEAD)"
# shellcheck disable=SC2086
tests_in_workspace "$WS" "$TOOLCHAIN_IMAGE" $tests \
  || fail "not green: an acceptance test's crate is not a workspace member on $commit"
cargo_test || fail "not green: cargo test fails on $commit"
log "$id attempt $attempt: green on $commit"

git push -q origin "$branch"
tests_csv="$(printf '%s\n' $tests | paste -sd, - | sed 's/,/, /g')"
gh issue comment "$issue" --repo "$REPO" --body "$(printf 'factory-result v1\nkind: build\nrig: rig-a\nbranch: %s\nbase: %s\ncommit: %s\ntests: %s' \
  "$branch" "$base" "$commit" "$tests_csv")" > /dev/null
popd > /dev/null

sleep 30  # LiteLLM writes spend a few seconds after a request, so read it once it has settled
python3 -I - "$RUN" "$id" "$attempt" "$base" "$commit" "$branch" \
  "$spend_v0" "$(key_spend "$LITELLM_KEY_VALIDATOR")" "$spend_s0" "$(key_spend "$LITELLM_KEY_RIG_A")" \
  >> "$AF/records/bootstrap.jsonl" <<'PY'
import json, sys
from pathlib import Path
run, bid, attempt, base, commit, branch, v0, v1, s0, s1 = sys.argv[1:]
def rig(role: str) -> dict:
    try:
        d = json.loads((Path(run) / f"{role}.json").read_text())
    except (OSError, ValueError):
        return {}
    return {k: d.get(k) for k in ("num_turns", "duration_ms", "total_cost_usd", "usage", "is_error")}
def delta(a: str, b: str) -> float | None:
    try:
        return round(float(b) - float(a), 6)
    except ValueError:
        return None
print(json.dumps({"id": bid, "attempt": int(attempt), "base": base, "commit": commit, "branch": branch,
                  "validator": rig("validator") | {"proxy_spend_usd": delta(v0, v1)},
                  "solver": rig("solver") | {"proxy_spend_usd": delta(s0, s1)}}))
PY
log "$id attempt $attempt: result commented on #$issue"
