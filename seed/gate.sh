#!/usr/bin/env bash
# seed/gate.sh: the stage 0 gate on hasami (plan: Stage 0, built by hand).
# One pass per run; the af-seed-gate timer starts it a minute after the last pass ends. For the
# next build result dev has commented, it checks in a clean container with no network that the
# acceptance tests fail on the base commit and the workspace passes on the named commit, then
# merges a PR of the branch and comments the verdict. Scaffolding: B-06 replaces it, B-11 deletes it.
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
# shellcheck source=seed/lib.sh
. "$SCRIPT_DIR/lib.sh"
REPO="scottrfrancis/agent-factory"
AF="${AF_HOME:-$HOME/af}"
TOOLCHAIN_IMAGE="af-toolchain:stage0"
# A build branch may not change what runs on the hosts or what the rigs are told.
# A build may add test files, but not change or delete one that exists on the base commit.
MERGED_TEST_RE='^crates/[^/]+/tests/'
TEST_EDIT_EXCEPTION=B-15
OUT_OF_SCOPE_RE='^(\.github/|seed/|images/|docs/|CLAUDE\.md$|AGENTS\.md$|\.gitignore$|config/(litellm|proxy-compose)\.yaml$)'

mkdir -p "$AF/logs" "$AF/gate" "$AF/records"
log() { printf '%s %s\n' "$(date -u +%FT%TZ)" "$*" >> "$AF/logs/gate.log"; }

exec 9>"$AF/seed-gate.lock"
flock -n 9 || exit 0
[ -e "$AF/STOP" ] && exit 0

cleanup() { popd > /dev/null 2>&1 || true; }
trap cleanup EXIT

action="" id="" issue="" title="" branch="" base="" commit="" tests=""
issues_json="$(gh issue list --repo "$REPO" --label build --state all --limit 200 \
  --json number,title,body,state,author,comments)"
eval "$(printf '%s' "$issues_json" | python3 -I "$SCRIPT_DIR/state.py" gate)"
[ "$action" = check ] || exit 0

ts="$(date -u +%Y%m%dT%H%M%SZ)"
WS="$AF/gate/$id-$ts"
log "$id: checking $commit on $branch (issue #$issue)"

verdict() {
  gh issue comment "$issue" --repo "$REPO" \
    --body "$(printf 'factory-verdict v1\ncommit: %s\nresult: %s' "$commit" "$1")" > /dev/null
  printf '{"id":"%s","commit":"%s","branch":"%s","result":"%s","at":"%s"}\n' \
    "$id" "$commit" "$branch" "$1" "$(date -u +%FT%TZ)" >> "$AF/records/gate.jsonl"
  log "$id: $1"
  exit 0
}

cargo_in_clean_container() {  # cargo subcommand args...; the workspace, offline, no network
  docker run --rm --network none --memory 8g -v "$WS:/work" "$TOOLCHAIN_IMAGE" \
    cargo "$@" --offline --workspace -q >> "$WS.cargo.log" 2>&1
}

git clone -q "https://github.com/$REPO.git" "$WS"
pushd "$WS" > /dev/null
git fetch -q origin "$branch" || verdict mismatch
[ "$(git rev-parse FETCH_HEAD)" = "$commit" ] || verdict mismatch
[ "$(git rev-parse origin/main)" = "$base" ] || verdict mismatch
git merge-base --is-ancestor "$base" "$commit" || verdict mismatch
for t in $tests; do git cat-file -e "$commit:$t" 2> /dev/null || verdict mismatch; done

if [ "$id" != B-11 ] && git diff --name-only "$base" "$commit" | grep -qE "$OUT_OF_SCOPE_RE"; then
  verdict out-of-scope
fi
if [ "$id" != "$TEST_EDIT_EXCEPTION" ] \
  && git diff --no-renames --diff-filter=MDT --name-only "$base" "$commit" | grep -qE "$MERGED_TEST_RE"; then
  verdict out-of-scope
fi

# Red: the base commit plus only the acceptance tests must fail.
git checkout -q "$base"
# shellcheck disable=SC2086  # state.py validated each path, so they hold no spaces
git checkout -q "$commit" -- $tests
# shellcheck disable=SC2086
if tests_in_workspace "$WS" "$TOOLCHAIN_IMAGE" $tests && cargo_in_clean_container test; then verdict not-red; fi

# Green: the named commit must build and pass.
git checkout -q -f "$commit"
git clean -fdq
# shellcheck disable=SC2086  # every acceptance test must really run
tests_in_workspace "$WS" "$TOOLCHAIN_IMAGE" $tests || verdict tests-failed
cargo_in_clean_container test --no-run || verdict build-failed
cargo_in_clean_container test || verdict tests-failed
popd > /dev/null

pr_url="$(gh pr create --repo "$REPO" --base main --head "$branch" --title "feat($id): ${title#"$id: "}" \
  --body "$(printf 'Build issue #%s, checked by the stage 0 gate: the acceptance tests fail on %s and the whole workspace passes on %s.\n\nCloses #%s' \
    "$issue" "$base" "$commit" "$issue")")"
gh pr merge "$pr_url" --repo "$REPO" --squash --delete-branch > /dev/null
gh issue close "$issue" --repo "$REPO" > /dev/null 2>&1 || true
verdict accepted
