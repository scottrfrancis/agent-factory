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
exec "$@"
