#!/usr/bin/env bash
# seed/studio-watch.sh: hasami's watchdog for Studio's oMLX (AI-013), until B-10's units replace it.
# Each run checks that oMLX answers /v1/models; a 401 without a key counts as up. After two failed
# checks in a row it posts once to #factory-talk, and it posts again when oMLX answers.
set -euo pipefail

URL="${OMLX_WATCH_URL:-http://192.168.4.7:8080/v1/models}"
AF="${AF_HOME:-$HOME/af}"
STATE="$AF/state/studio-watch"
ENV_FILE="$HOME/.config/agent-factory/env"
mkdir -p "$AF/state" "$AF/logs"

# shellcheck source=/dev/null
. "$ENV_FILE"
: "${FACTORY_SLACK_CHANNEL:?FACTORY_SLACK_CHANNEL is not set in $ENV_FILE}"

post() {
  openclaw message send --channel slack --target "$FACTORY_SLACK_CHANNEL" -m "$1" > /dev/null 2>&1
}

code="$(curl -s -o /dev/null -m 10 -w '%{http_code}' "$URL" || true)"
status=up fails=0
[ -r "$STATE" ] && read -r status fails < "$STATE"

case "$code" in
  200|401)
    if [ "$status" = down ]; then post "Studio's oMLX is answering again (HTTP $code). Rig C has its model back."; fi
    status=up fails=0 ;;
  *)
    fails=$((fails + 1))
    if [ "$status" = up ] && [ "$fails" -ge 2 ]; then
      post "Studio's oMLX has not answered two checks in a row (last: HTTP ${code:-none}). Rig C has no model until Studio is back."
      status=down
    fi ;;
esac

printf '%s %s\n' "$status" "$fails" > "$STATE"
printf '%s http=%s %s fails=%s\n' "$(date -u +%FT%TZ)" "${code:-000}" "$status" "$fails" >> "$AF/logs/studio-watch.log"
