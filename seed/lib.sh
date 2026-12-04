# seed/lib.sh: helpers shared by factory.sh and gate.sh (stage 0, deleted by B-11).
# shellcheck shell=bash

# tests_in_workspace WS IMAGE TEST_PATH...
# Succeeds when the crate holding every acceptance test is a member of the cargo workspace in WS,
# so `cargo test --workspace` really runs those tests. It fails when a crate does not exist yet or
# the workspace does not parse. Such tests cannot pass: before the work that counts as red, and
# after the work it counts as a failure.
tests_in_workspace() {
  local ws=$1 image=$2 members t
  shift 2
  members="$(docker run --rm --network none -v "$ws:/work" "$image" \
      cargo metadata --offline --no-deps --format-version 1 2> /dev/null \
    | python3 -I -c 'import json, os, sys
d = json.load(sys.stdin)
for p in d["packages"]:
    print(os.path.relpath(os.path.dirname(p["manifest_path"]), d["workspace_root"]))' 2> /dev/null)" \
    || return 1
  for t in "$@"; do
    printf '%s\n' "$members" | grep -qxF "$(dirname "$(dirname "$t")")" || return 1
  done
}
