#!/bin/sh
# The dev host's docker for the line runner (B-82). Every call is logged on one line to
# __F__/docker.log, its arguments joined by the unit separator (octal 037), and the environment the
# call ran in is appended to __F__/docker-env.log. Containers live under __F__/ctr as NAME.pid and
# NAME.labels (one `key=value` per line). Controls are files in __F__, named by the container:
#   hold.NAME     the container prints its first stream line and then waits until release.NAME exists
#                 or the container is killed
#   exit.NAME     the container exits with the status in the file, after its stream
# What a container saw is kept in __F__/seen.NAME/: `prompt` (its stdin), `puzzle` (the files
# under /puzzle, with the content of puzzle.md in `puzzle.md`), `layers` (a listing of /layers),
# `work` (a listing of /work at start) and `args` (its argv, one per line). `started.NAME` marks
# the container as running. It writes `solution.txt` into /work.
#   ps [-a] [-q] --filter label=K=V ... [--format F]   prints the names of the containers holding every label
#   kill|stop|rm NAME...                                logged in docker-stop.log as `<cmd> <NAME>`, ends the container
F=__F__
{ printf '%s\037' "$@"; echo; } >> $F/docker.log
env >> $F/docker-env.log
mkdir -p $F/ctr
cmd=$1; shift
case "$cmd" in
  ps)
    filters=; prev=
    for a in "$@"; do
      [ "$prev" = --filter ] && filters="$filters
${a#label=}"
      prev=$a
    done
    for f in $F/ctr/*.labels; do
      [ -f "$f" ] || continue
      ok=1
      for want in $(printf '%s\n' "$filters" | grep .); do grep -qxF -- "$want" "$f" || ok=0; done
      [ $ok = 1 ] && basename "$f" .labels
    done
    exit 0;;
  kill|stop|rm)
    for a in "$@"; do
      case "$a" in -*) continue;; esac
      echo "$cmd $a" >> $F/docker-stop.log
      if [ -f "$F/ctr/$a.pid" ]; then kill "$(cat "$F/ctr/$a.pid")" 2>/dev/null; fi
      rm -f "$F/ctr/$a.pid" "$F/ctr/$a.labels"
    done
    exit 0;;
  run) ;;
  *) exit 0;;
esac

name=; ws=; pz=; ly=; prev=
: > $F/args.$$
for a in "$@"; do
  echo "$a" >> $F/args.$$
  case "$prev" in
    --name) name=$a;;
    --label) echo "$a" >> $F/labels.$$;;
  esac
  case "$a" in
    *dst=/work*) ws=${a#*src=}; ws=${ws%%,*};;
    *dst=/puzzle*) pz=${a#*src=}; pz=${pz%%,*};;
    *dst=/layers*) ly=${a#*src=}; ly=${ly%%,*};;
  esac
  prev=$a
done
[ -n "$name" ] || { echo "no --name" >&2; exit 125; }
S=$F/seen.$name
mkdir -p $S
mv $F/args.$$ $S/args
[ -f $F/labels.$$ ] && mv $F/labels.$$ $F/ctr/$name.labels || : > $F/ctr/$name.labels
echo $$ > $F/ctr/$name.pid
cat > $S/prompt
[ -n "$pz" ] && ls "$pz" > $S/puzzle && cp "$pz/puzzle.md" $S/puzzle.md 2>/dev/null
[ -n "$ly" ] && ls "$ly" > $S/layers
[ -n "$ws" ] && ls -A "$ws" > $S/work
echo started > $F/started.$name
n=0
while IFS= read -r line; do
  n=$((n + 1))
  printf '%s\n' "$line"
  if [ $n -eq 1 ]; then
    while [ -f $F/hold.$name ] && [ ! -f $F/release.$name ]; do sleep 0.1; done
  fi
done < $F/stream.jsonl
[ -n "$ws" ] && echo built > "$ws/solution.txt"
rm -f $F/ctr/$name.pid $F/ctr/$name.labels
[ -f $F/exit.$name ] && exit "$(cat $F/exit.$name)"
exit 0
