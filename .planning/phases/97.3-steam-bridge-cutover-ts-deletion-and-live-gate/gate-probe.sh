#!/bin/sh
# gate-probe.sh <label> -- read-only probe for the 97.3 live gate (labels such as prep and quit-97.3).
#
# Observes only: it sends no signal and starts nothing but ps, grep, sed, awk, tail,
# date, mkdir, chmod and cp. It writes only under ~/Library/Logs/GameLib/gate-97.3/:
#   probe.log                  appended: a labelled, HOME-redacted process snapshot
#                              (Wine processes, the bridge helper, gameoverlayui, the shell)
#   steam.log                  appended: a labelled block of Mac Steam's own tracked-process
#                              lines (which pids Steam counts as running for each AppID)
#   <label>.gamelib.log        copy of gamelib.log   (gamelib.log rotates on every app start)
#   <label>.gamelib.log.old    copy of gamelib.log.old, when present
# The steam.log block reads exactly two files in Steam's own log folder (the process-tracking
# log and the console log), keeps only their tracking lines (no account names), and reads
# nothing else of Steam's. Every $HOME in what it writes is replaced by ~.
set -eu

# One alternation: what the process snapshot keeps (case-insensitive, extended regex).
PATTERN='\.exe|wineserver|wine64|wine-preloader|winedevice|steam-bridge-helper|gamelib-shell|gameoverlayui'

if [ "$#" -ne 1 ] || ! printf '%s' "$1" | grep -Eq '^[a-z0-9-]+$'; then
  echo "usage: gate-probe.sh <label>   (label matches ^[a-z0-9-]+\$)" >&2
  exit 2
fi
LABEL=$1
OUT="$HOME/Library/Logs/GameLib/gate-97.3"
LOGS="$HOME/Library/Logs/GameLib"
STEAMLOGS="$HOME/Library/Application Support/Steam/logs"
mkdir -p "$OUT"
chmod 700 "$OUT"

{
  echo "== $LABEL $(date '+%Y-%m-%dT%H:%M:%S%z')"
  ps -axo pid=,ppid=,pgid=,lstart=,command= \
    | grep -iE "$PATTERN" \
    | grep -vF 'grep -iE' | grep -vF 'gate-probe' \
    | sed "s|$HOME|~|g" || true
} >>"$OUT/probe.log"

# Mac Steam's own view of what is running: the last tracking lines per file, nothing else.
{
  echo "== $LABEL $(date '+%Y-%m-%dT%H:%M:%S%z')"
  if [ -f "$STEAMLOGS/gameprocess_log.txt" ]; then
    grep -E 'AppID [0-9]+ (adding PID|no longer tracking PID)' "$STEAMLOGS/gameprocess_log.txt" \
      | tail -n 40 | sed "s|$HOME|~|g" || true
  else
    echo "steam: gameprocess_log.txt not found"
  fi
  if [ -f "$STEAMLOGS/console_log.txt" ]; then
    grep -E 'Game process (added|removed|updated)' "$STEAMLOGS/console_log.txt" \
      | tail -n 20 | sed "s|$HOME|~|g" || true
  else
    echo "steam: console_log.txt not found"
  fi
} >>"$OUT/steam.log"

[ -f "$LOGS/gamelib.log" ] && cp -p "$LOGS/gamelib.log" "$OUT/$LABEL.gamelib.log"
[ -f "$LOGS/gamelib.log.old" ] && cp -p "$LOGS/gamelib.log.old" "$OUT/$LABEL.gamelib.log.old"

# Count this label's snapshot lines: everything after its header up to the next header.
count_block() {
  awk -v h="== $LABEL " 'index($0,"== ")==1{on=(index($0,h)==1)?1:0;if(on){n=0};next} on{n++} END{print n+0}' "$1"
}
N=$(count_block "$OUT/probe.log")
S=$(count_block "$OUT/steam.log")
echo "$LABEL: $N process lines, $S steam tracking lines"
