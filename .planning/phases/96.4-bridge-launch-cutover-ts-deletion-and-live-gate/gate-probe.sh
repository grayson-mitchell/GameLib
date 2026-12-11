#!/bin/sh
# gate-probe.sh <label> -- read-only probe for the 96.4 live gate.
#
# Observes only: it sends no signal and starts nothing but ps, grep, sed, date,
# mkdir, chmod, cp and basename. It writes only under
# ~/Library/Logs/GameLib/gate-96.4/:
#   probe.log                  appended: a labelled, HOME-redacted process snapshot
#   <label>.gamelib.log        copy of gamelib.log   (gamelib.log rotates on every app start)
#   <label>.gamelib.log.old    copy of gamelib.log.old, when present
# Every $HOME in the snapshot is replaced by ~ so no user path or name is written.
set -eu

if [ "$#" -ne 1 ] || ! printf '%s' "$1" | grep -Eq '^[a-z0-9-]+$'; then
  echo "usage: gate-probe.sh <label>   (label matches ^[a-z0-9-]+\$)" >&2
  exit 2
fi
LABEL=$1
OUT="$HOME/Library/Logs/GameLib/gate-96.4"
LOGS="$HOME/Library/Logs/GameLib"
mkdir -p "$OUT"
chmod 700 "$OUT"

{
  echo "== $LABEL $(date '+%Y-%m-%dT%H:%M:%S%z')"
  ps -axo pid=,ppid=,pgid=,lstart=,command= \
    | grep -iE '\.exe|wineserver|wine64|wine-preloader|winedevice|gamelib-steam-bridge-helper|gamelib-shell' \
    | grep -vF 'grep -iE' | grep -vF 'gate-probe' \
    | sed "s|$HOME|~|g" || true
} >>"$OUT/probe.log"

[ -f "$LOGS/gamelib.log" ] && cp -p "$LOGS/gamelib.log" "$OUT/$LABEL.gamelib.log"
[ -f "$LOGS/gamelib.log.old" ] && cp -p "$LOGS/gamelib.log.old" "$OUT/$LABEL.gamelib.log.old"

# Count this label's snapshot lines: everything after its header up to the next header.
N=$(awk -v h="== $LABEL " 'index($0,"== ")==1{on=(index($0,h)==1)?1:0;if(on){n=0};next} on{n++} END{print n+0}' "$OUT/probe.log")
echo "$LABEL: $N process lines"
