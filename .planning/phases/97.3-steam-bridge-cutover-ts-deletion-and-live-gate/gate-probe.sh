#!/bin/sh
# gate-probe.sh <label> -- read-only probe for the 97.3 live gate (labels such as prep and quit-97.3).
#
# Observes only: it sends no signal and starts nothing but ps, grep, sed, awk, tail, sort,
# date, mkdir, chmod, cp and, for overlay-* labels, vmmap. It writes only under
# ~/Library/Logs/GameLib/gate-97.3/:
#   probe.log                  appended: a labelled, HOME-redacted process snapshot
#                              (Wine processes, the bridge helper, gameoverlayui, the shell)
#   <label>.vmmap.txt          overlay-* labels only: the last attach line of gamelib.log and,
#                              for that line's game pid and each running game .exe, which
#                              overlay libraries vmmap shows loaded. Run it while the game is open.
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

# The overlay items need vmmap while the game is still running; afterwards it is too late.
case "$LABEL" in
  overlay-*)
    VM="$OUT/$LABEL.vmmap.txt"
    {
      echo "== $LABEL $(date '+%Y-%m-%dT%H:%M:%S%z')"
      ATTACH=''
      [ -f "$LOGS/gamelib.log" ] && ATTACH=$(grep -E 'overlay attach: (attached|not attached)' "$LOGS/gamelib.log" | tail -n 1 || true)
      echo "attach line: ${ATTACH:-none}"
      APID=$(printf '%s\n' "$ATTACH" | sed -nE 's/.*game pid=([0-9]+).*/\1/p')
      EXES=$(ps -axo pid=,command= \
        | grep -iE '\.exe' \
        | grep -viE 'winedevice|services\.exe|plugplay|explorer\.exe|rpcss|svchost|conhost|start\.exe|winewrapper|grep -' \
        | awk '{print $1}' | head -n 15 || true)
      for pid in $(printf '%s\n%s\n' "$APID" "$EXES" | grep -E '^[0-9]+$' | sort -un); do
        CMD=$(ps -o command= -p "$pid" | sed "s|$HOME|~|g" || true)
        if [ -z "$CMD" ]; then
          echo "pid $pid: not running"
          continue
        fi
        echo "pid $pid: $CMD"
        MAP=$(vmmap "$pid" 2>/dev/null || true)
        if [ -z "$MAP" ]; then
          echo "  vmmap: no output"
          continue
        fi
        LIBS=$(printf '%s\n' "$MAP" \
          | grep -oiE '[^/ ]*(gameoverlayrenderer|steamloader|overlay_shim|overlay_input)[^/ ]*\.dylib' \
          | sort -u || true)
        if [ -n "$LIBS" ]; then
          printf '%s\n' "$LIBS" | sed 's/^/  loaded: /'
        else
          echo "  loaded: no overlay library"
        fi
      done
    } | sed "s|$HOME|~|g" >>"$VM"
    ;;
esac

# Count this label's snapshot lines: everything after its header up to the next header.
count_block() {
  awk -v h="== $LABEL " 'index($0,"== ")==1{on=(index($0,h)==1)?1:0;if(on){n=0};next} on{n++} END{print n+0}' "$1"
}
N=$(count_block "$OUT/probe.log")
S=$(count_block "$OUT/steam.log")
echo "$LABEL: $N process lines, $S steam tracking lines"
