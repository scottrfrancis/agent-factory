#!/bin/sh
# systemd-inhibit: logs its call, then runs the command it wraps.
F=__F__
{ printf '%s\037' "$@"; echo; } >> $F/inhibit.log
while [ $# -gt 0 ]; do
  case "$1" in
    --what|--who|--why|--mode) shift 2;;
    -*) shift;;
    *) break;;
  esac
done
# Control wrapper-fails: the wrapper exits 1 without starting the rig's `docker run`, as
# systemd-inhibit did on 2026-12-06. A wrapped `docker wait` (the model's hold) is unaffected.
if [ -f $F/wrapper-fails ] && [ "$1" = docker ] && [ "$2" = run ]; then
  echo "systemd-inhibit: failed to inhibit" >&2
  exit 1
fi
exec "$@"
