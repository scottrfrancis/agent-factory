#!/bin/sh
# ssh to the laptop: ignores the host, sets SSH_ORIGINAL_COMMAND to the requested command and
# runs af-remote locally, as sshd runs a forced command. Like sshd, it ends the command (SIGHUP)
# when the session ends, whether the script exits or is killed. Controls in __F__/ssh.mode:
#   unreachable   exits 255 with no output, as ssh does when the host does not answer
#   drop          for `run`, passes two lines of output and then ends the session with 255
#   refuse        for `run`, asks af-remote for `run --evil`, which it refuses
#   vanish        before `collect NAME`, the container NAME is gone from the laptop
#   fail-collect  `collect ...` exits 1 with no output
F=__F__
env >> $F/ssh-env.log
{ printf '%s\037' "$@"; echo; } >> $F/ssh.log
mode=$(cat $F/ssh.mode 2>/dev/null)
host=; cmd=; skip=0
for a in "$@"; do
  if [ $skip = 1 ]; then skip=0; continue; fi
  case "$a" in
    -i|-o|-p|-l|-F|-J|-b|-c|-E|-L|-R|-D|-S|-W) skip=1;;
    -*) ;;
    *) if [ -z "$host" ]; then host=$a; else cmd="${cmd:+$cmd }$a"; fi;;
  esac
done
echo "$cmd" >> $F/ssh-cmds.log
if [ "$mode" = unreachable ]; then
  echo "ssh: connect to host $host port 22: Operation timed out" >&2
  exit 255
fi
word=${cmd%% *}
if [ "$mode" = fail-collect ] && [ "$word" = collect ]; then
  echo "af-remote: could not collect" >&2
  exit 1
fi
if [ "$mode" = vanish ] && [ "$word" = collect ]; then rm -f $F/laptop/ctr/${cmd#collect }.state; fi
if [ "$mode" = refuse ] && [ "$word" = run ]; then cmd="run --evil"; fi
in=/dev/null
if [ "$word" = run ]; then
  n=$(cat $F/ssh.n 2>/dev/null || echo 0); n=$((n + 1)); echo $n > $F/ssh.n
  cat > $F/bundle.$n.tar
  in=$F/bundle.$n.tar
fi
run() {
  env -i HOME=__H__/home PATH=$F/laptop-bin:/usr/bin:/bin AF_REMOTE_HOME=__H__/af-remote \
    AF_REMOTE_MODEL_FILE=__H__/model.gguf AF_REMOTE_MODEL_WAIT_SECONDS=3 \
    SSH_ORIGINAL_COMMAND="$cmd" "__AFREMOTE__" "$@"
}
if [ "$mode" = drop ] && [ "$word" = run ]; then
  run < "$in" | head -n 2
  exit 255
fi
run < "$in" &
child=$!
( while kill -0 $$ 2>/dev/null; do sleep 0.3; done; kill -HUP $child 2>/dev/null ) &
wd=$!
wait $child
st=$?
kill $wd 2>/dev/null
exit $st
