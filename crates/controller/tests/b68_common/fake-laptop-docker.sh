#!/bin/sh
# The laptop's docker, for af-remote. Every call is logged on one line, its arguments joined by
# the unit separator (octal 037). State lives under __F__/laptop. Controls are files in __F__:
#   model.fail    `docker run` of the model container fails
#   health.fail   the model's health check fails
#   hold          the rig's stream stops after its first line until the file `release` exists
#   hang          the rig's stream stops after its first line for good (until the container is killed)
#   rig-run-exit  the rig's `docker run` exits with the status in this file before it creates a container
#   rig-exit      the rig's `docker run` exits with the status in this file after its stream, as a harness would
#   (B-65) the model container keeps its --label k=v pairs in $L/labels; `inspect` of af-llama prints them
#                 in `Config.Labels` (no format, `{{json .Config.Labels}}` or `{{index .Config.Labels "k"}}`);
#                 a rig container keeps seat.json and the overlay as seat.NAME.json and overlay.NAME.yml
#   (B-68) a rig container's mounted pi models file is kept as pimodels.NAME.json, and its bundle's seat.json as seatjson.NAME
#   forever       after its lines the rig goes on emitting an event every 0.2 s (up to 20 s)
F=__F__
L=$F/laptop
mkdir -p $L/ctr
{ printf '%s\037' "$@"; echo; } >> $F/laptop-docker.log
cmd=$1; shift

labels_json() {
  out=
  if [ -f $L/labels ]; then
    while IFS= read -r kv; do
      [ -n "$kv" ] || continue
      out="${out:+$out,}\"${kv%%=*}\":\"${kv#*=}\""
    done < $L/labels
  fi
  printf '{%s}' "$out"
}

fmt=
prev=
for a in "$@"; do
  case "$prev" in --format|-f) fmt=$a;; esac
  prev=$a
done
last=
for a in "$@"; do last=$a; done

case "$cmd" in
  network)
    sub=$1
    case "$sub" in
      create) touch $L/net; echo af-g; exit 0;;
      inspect) [ -f $L/net ] && { echo '[{"Name":"af-g","Internal":true}]'; exit 0; }; echo "Error: No such network" >&2; exit 1;;
      *) exit 0;;
    esac;;
  ps)
    [ -f $L/model ] && echo af-llama
    exit 0;;
  inspect|container)
    [ "$cmd" = container ] && shift
    name=$last
    if [ "$name" = af-llama ]; then
      [ -f $L/model ] || { echo "Error: No such object: af-llama" >&2; exit 1; }
      state='{"Running":true,"Status":"running","StartedAt":"2026-12-08T02:59:00.000Z","FinishedAt":"0001-01-01T00:00:00Z"}'
    else
      [ -f $L/ctr/$name.state ] || { echo "Error: No such object: $name" >&2; exit 1; }
      state=$(cat $L/ctr/$name.state)
    fi
    if [ "$name" = af-llama ] && [ -n "$fmt" ]; then
      case "$fmt" in
        *index*Config.Labels*)
          key=$(printf '%s' "$fmt" | sed -n 's/.*index *\.Config\.Labels *"\([^"]*\)".*/\1/p')
          val=
          [ -f $L/labels ] && val=$(grep "^$key=" $L/labels | head -1 | cut -d= -f2-)
          printf '%s\n' "$val"; exit 0;;
        *json*Config.Labels*) labels_json; echo; exit 0;;
      esac
    fi
    if [ -n "$fmt" ]; then
      run=$(printf '%s' "$state" | sed -n 's/.*"Running":\([a-z]*\).*/\1/p')
      st=$(printf '%s' "$state" | sed -n 's/.*"StartedAt":"\([^"]*\)".*/\1/p')
      fi=$(printf '%s' "$state" | sed -n 's/.*"FinishedAt":"\([^"]*\)".*/\1/p')
      status=$(printf '%s' "$state" | sed -n 's/.*"Status":"\([^"]*\)".*/\1/p')
      printf '%s\n' "$fmt" | sed -e "s|{{ *\.State\.Running *}}|$run|g" -e "s|{{ *\.State\.StartedAt *}}|$st|g" \
        -e "s|{{ *\.State\.FinishedAt *}}|$fi|g" -e "s|{{ *\.State\.Status *}}|$status|g"
    else
      if [ "$name" = af-llama ]; then
        printf '[{"Name":"/%s","State":%s,"Config":{"Labels":%s}}]\n' "$name" "$state" "$(labels_json)"
      else
        printf '[{"Name":"/%s","State":%s}]\n' "$name" "$state"
      fi
    fi
    exit 0;;
  kill|stop|rm)
    echo "$cmd $*" >> $F/laptop-stop.log
    for a in "$@"; do
      case "$a" in -*) continue;; esac
      if [ "$a" = af-llama ]; then rm -f $L/model $L/labels; fi
      if [ -f "$L/ctr/$a.pid" ]; then kill "$(cat $L/ctr/$a.pid)" 2>/dev/null; rm -f "$L/ctr/$a.pid"; fi
    done
    exit 0;;
  image|images|version|info|pull|load) echo '[{}]'; exit 0;;
  run) ;;
  *) exit 0;;
esac

# docker run: the model container, the model's health check, or a rig container.
name=; ws=; pz=; omp=; layers=; image=; pim=
prev=
for a in "$@"; do
  case "$prev" in --name) name=$a;; esac
  case "$a" in
    *dst=/work*) ws=${a#*src=}; ws=${ws%%,*};;
    *dst=/puzzle*) pz=${a#*src=}; pz=${pz%%,*};;
    *dst=/home/rig/.omp*) omp=${a#*src=}; omp=${omp%%,*};;
    *dst=/home/rig/.pi/agent/models.json*) pim=${a#*src=}; pim=${pim%%,*};;
    *dst=/layers*) layers=${a#*src=}; layers=${layers%%,*};;
    af-puzzle:*) image=$a;;
    curl|wget|*/health*) echo health >> $F/laptop-health.log; [ -f $F/health.fail ] && exit 22; exit 0;;
  esac
  prev=$a
done

if [ "$name" = af-llama ]; then
  : > $L/labels.new
  prev=
  for a in "$@"; do
    [ "$prev" = --label ] && printf '%s\n' "$a" >> $L/labels.new
    prev=$a
  done
  mv $L/labels.new $L/labels
  [ -f $F/model.fail ] && { echo "docker: Error response from daemon: could not select device driver" >&2; exit 125; }
  touch $L/model
  echo 0123456789abcdef
  exit 0
fi

if [ -z "$image" ] || [ -z "$ws" ]; then
  # A one-shot command in the rig image, such as `omp --version`.
  case " $* " in
    *" omp --version "*) echo "omp/19.1.1"; exit 0;;
  esac
  exit 0
fi

# The rig container.
if [ -f $F/rig-run-exit ]; then
  echo "docker: Error response from daemon: could not start the container" >&2
  exit "$(cat $F/rig-run-exit)"
fi
printf '%s\n' "$$" > $L/ctr/$name.pid
printf '{"Running":false,"Status":"exited","StartedAt":"2026-12-08T03:00:00.250Z","FinishedAt":"2026-12-08T03:00:42.750Z"}' > $L/ctr/$name.state
cat > $F/rig-stdin.$name
# (B-68) the pi models file mounted over the image's, and the seat.json of the bundle
[ -n "$pim" ] && [ -f "$pim" ] && cp "$pim" $F/pimodels.$name.json
[ -f "$(dirname "$ws")/seat.json" ] && cp "$(dirname "$ws")/seat.json" $F/seatjson.$name
[ -f "$omp/../seat.json" ] && cp "$omp/../seat.json" $F/seat.$name.json
[ -f "$omp/config.yml" ] && cp "$omp/config.yml" $F/overlay.$name.yml
[ -f "$omp/agent/models.yml" ] && cp "$omp/agent/models.yml" $F/models.$name.yml
if [ -n "$omp" ] && touch "$omp/probe" 2>/dev/null; then rm -f "$omp/probe"; echo writable > $F/omp-writable.$name; fi
[ -f "$ws/CLAUDE.md" ] && cp "$ws/CLAUDE.md" $F/seen-claude.$name
[ -n "$pz" ] && ls "$pz" > $F/seen-puzzle.$name
[ -n "$layers" ] && ls "$layers" > $F/seen-layers.$name
n=0
while IFS= read -r line; do
  n=$((n + 1))
  printf '%s\n' "$line"
  if [ $n -eq 1 ]; then
    if [ -f $F/hang ]; then exec sleep 120; fi
    while [ -f $F/hold ] && [ ! -f $F/release ]; do sleep 0.1; done
    mkdir -p "$ws/day05/src"
    [ -f "$ws/Cargo.toml" ] || printf '[workspace]\nmembers = ["day05"]\n' > "$ws/Cargo.toml"
    printf '[package]\nname = "day05"\nversion = "0.1.0"\nedition = "2024"\n' > "$ws/day05/Cargo.toml"
    echo 'fn main() {}' > "$ws/day05/src/main.rs"
    printf 'target/\n' > "$ws/.gitignore"
    { echo '#!/bin/sh'; echo '[ -n "$FAKE_IN_DOCKER" ] || echo host >> __F__/host-ran'; echo 'read n < input.txt; echo $((n * 2))'; } > "$ws/solution.sh"
    chmod +x "$ws/solution.sh"
  fi
done < $F/stream.jsonl
if [ -f $F/forever ]; then
  i=0
  while [ $i -lt 100 ]; do printf '%s\n' '{"type":"turn_start"}'; sleep 0.2; i=$((i + 1)); done
fi
[ -f $F/rig-exit ] && exit "$(cat $F/rig-exit)"
exit 0
