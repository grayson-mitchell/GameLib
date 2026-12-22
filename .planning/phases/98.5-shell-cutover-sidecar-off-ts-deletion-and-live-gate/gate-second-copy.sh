#!/usr/bin/env bash
# gate-second-copy.sh -- measure what a SECOND copy of GameLib hands to the running one (98.5-33, gap G-98.5-20).
#
#   gate-second-copy.sh BINARY link|plain
#
# BINARY is the path of a `gamelib-shell` binary (a debug build is enough). The script:
#   1. makes a short-named private folder under /tmp (a socket path has a small length limit), a throwaway HOME in it, and a minimal
#      app bundle around a copy of BINARY with its own bundle identifier, no Dock icon and no claimed link scheme;
#   2. listens on the single-instance socket path under the throwaway HOME with a small Python listener (the "running GameLib");
#   3. starts the bundle with `open -n --env HOME=<throwaway home>` (given a ping link in `link` mode, nothing in `plain` mode),
#      the way macOS starts a second copy for a clicked link, waits at most 15 seconds, and prints ONE last line:
#        received: deep-link   the listener was handed a gamelib:// link
#        received: focus       the listener was only asked to come to the front
#        received: nothing     the listener heard nothing in 15 seconds
#
# Registration (rules of 98.5-33): nothing is registered or unregistered but this script's own throwaway bundle, whose path is the
# ONLY argument ever given to lsregister (`-f` in the fallback, `-u` always). No other copy is registered, unregistered or opened, and
# no database is reset. Launching a bundle makes LaunchServices note it, so `-u` runs on every exit, a failed one and an interrupted
# one too, and then the script checks that (a) the LaunchServices dump holds no path of its own folder and (b) the `gamelib:` link
# handler is the app it was before. If either check fails it prints `cleanup: failed ...` and exits non-zero, and nothing else is
# tried to repair it.
#
#   FALLBACK=1  make the bundle claim the `gamelib` scheme for the seconds it runs (only if `open` will not give a link to a bundle
#               that claims no scheme). The script says on stderr when it used it.
set -uo pipefail

SCRIPT_DIR=$(cd "$(dirname "$0")" && pwd)
LSREGISTER=/System/Library/Frameworks/CoreServices.framework/Frameworks/LaunchServices.framework/Support/lsregister
WAIT_SECONDS=15
LINK='gamelib://ping?probe=second-copy'

usage() {
  echo "usage: gate-second-copy.sh BINARY link|plain" >&2
  exit 2
}

[ "$#" -eq 2 ] || usage
BIN=$1
MODE=$2
case "$MODE" in link | plain) ;; *) usage ;; esac
[ -f "$BIN" ] && [ -x "$BIN" ] || {
  echo "gate-second-copy: no executable at $BIN" >&2
  exit 2
}
BIN=$(cd "$(dirname "$BIN")" && pwd -P)/$(basename "$BIN")

handler_path() { bash "$SCRIPT_DIR/gate-coldlink-loop.sh" handler 2>/dev/null | head -n 1; }

HANDLER_BEFORE=$(handler_path)
[ -n "$HANDLER_BEFORE" ] || {
  echo "gate-second-copy: macOS names no app for a gamelib: link, so the cleanup check could not be made; nothing was started" >&2
  exit 2
}
echo "handler before: $HANDLER_BEFORE" >&2

WORK=$(mktemp -d /tmp/g2cXXXXXX)
TOKEN=$(basename "$WORK")
case "$WORK" in /tmp/g2c??????) ;; *)
  echo "gate-second-copy: unexpected work folder $WORK" >&2
  exit 2
  ;;
esac
HOME_T=$WORK/h
APP=$WORK/G.app
SOCK_DIR=$HOME_T/Library/Application\ Support/gamelib
SOCK=$SOCK_DIR/gamelib-single-instance.sock
OUT=$WORK/out.txt
LISTENER_PID=''
CLEANED=0
CLEANUP_PROBLEM=''

mkdir -p "$SOCK_DIR" "$APP/Contents/MacOS"
chmod 700 "$SOCK_DIR"
cp "$BIN" "$APP/Contents/MacOS/gamelib-shell"
cat >"$APP/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
  <key>CFBundleExecutable</key><string>gamelib-shell</string>
  <key>CFBundleIdentifier</key><string>test.gamelib.secondcopy.$TOKEN</string>
  <key>CFBundleName</key><string>G</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleVersion</key><string>1</string>
  <key>LSUIElement</key><true/>
$(if [ "${FALLBACK:-0}" = 1 ]; then
  printf '  <key>CFBundleURLTypes</key><array><dict><key>CFBundleURLName</key><string>second-copy</string><key>CFBundleURLSchemes</key><array><string>gamelib</string></array></dict></array>\n'
fi)
</dict></plist>
PLIST

# Own processes only: those whose executable lies inside this script's own bundle.
own_pids() {
  local pid exe
  for pid in $(pgrep -f "$APP/" 2>/dev/null || true); do
    exe=$(ps -o comm= -p "$pid" 2>/dev/null || true)
    case "$exe" in "$APP/"* | "/private$APP/"*) printf '%s\n' "$pid" ;; esac
  done
}

end_own_processes() {
  local pid
  for pid in $(own_pids); do kill -TERM "$pid" 2>/dev/null || true; done
  sleep 0.3
  for pid in $(own_pids); do kill -KILL "$pid" 2>/dev/null || true; done
}

cleanup() {
  [ "$CLEANED" = 0 ] || return 0
  CLEANED=1
  end_own_processes
  if [ -n "$LISTENER_PID" ]; then
    kill "$LISTENER_PID" 2>/dev/null || true
    wait "$LISTENER_PID" 2>/dev/null || true
  fi
  # The one registration call this script ever makes besides the fallback's own: its own bundle, by its own path.
  "$LSREGISTER" -u "$APP" >/dev/null 2>&1 || true
  rm -rf "$WORK"
  local left handler_after
  [ ! -e "$WORK" ] || CLEANUP_PROBLEM="$CLEANUP_PROBLEM folder-still-there($WORK)"
  left=$("$LSREGISTER" -dump 2>/dev/null | grep -cF "$TOKEN" || true)
  [ "${left:-0}" = 0 ] || CLEANUP_PROBLEM="$CLEANUP_PROBLEM registered-lines-with-own-path($left)"
  handler_after=$(handler_path)
  [ "$handler_after" = "$HANDLER_BEFORE" ] || CLEANUP_PROBLEM="$CLEANUP_PROBLEM handler-changed(before=$HANDLER_BEFORE after=${handler_after:-none})"
}

on_signal() {
  cleanup
  [ -z "$CLEANUP_PROBLEM" ] || echo "cleanup: failed:$CLEANUP_PROBLEM" >&2
  exit 130
}
trap cleanup EXIT
trap on_signal INT TERM HUP

# The listener: the "running GameLib". One connection, one line, 4096 bytes at most (the real accept loop's own bound).
LISTENER='
import os, socket, sys
sock_path, out_path, wait = sys.argv[1], sys.argv[2], float(sys.argv[3])
s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
s.bind(sock_path)
os.chmod(sock_path, 0o600)
s.listen(4)
import time
deadline = time.time() + wait
try:
    # The single-instance probe connects and closes without a line (the real accept loop skips it too), so read connections
    # until one carries a line.
    while time.time() < deadline:
        s.settimeout(max(0.1, deadline - time.time()))
        c, _ = s.accept()
        c.settimeout(2)
        buf = b""
        while b"\n" not in buf and len(buf) < 4096:
            chunk = c.recv(4096 - len(buf))
            if not chunk:
                break
            buf += chunk
        line = buf.split(b"\n")[0].decode("utf-8", "replace").strip()
        if not line:
            continue
        kind = "focus" if line == "__GAMELIB_FOCUS__" else ("deep-link" if line.startswith("gamelib://") else "nothing")
        open(out_path + ".t", "w").write(repr(time.time()))
        open(out_path + ".raw", "w").write(repr(buf[:80]))
        open(out_path, "w").write(kind)
        break
except Exception:
    pass
'
python3 -I -c "$LISTENER" "$SOCK" "$OUT" "$WAIT_SECONDS" &
LISTENER_PID=$!
for _ in $(seq 1 50); do
  [ -S "$SOCK" ] && break
  sleep 0.1
done
[ -S "$SOCK" ] || {
  echo "gate-second-copy: the listener did not come up" >&2
  cleanup
  exit 2
}

if [ "${FALLBACK:-0}" = 1 ]; then
  echo "gate-second-copy: FALLBACK in use: the throwaway bundle claims the gamelib scheme while it runs" >&2
  "$LSREGISTER" -f "$APP" >/dev/null 2>&1 || true
fi

T_START=$(python3 -I -c 'import time; print(repr(time.time()))')
if [ "$MODE" = link ]; then
  open -n -a "$APP" --env HOME="$HOME_T" "$LINK" || echo "gate-second-copy: open returned non-zero" >&2
else
  open -n -a "$APP" --env HOME="$HOME_T" || echo "gate-second-copy: open returned non-zero" >&2
fi

waited=0
while [ ! -s "$OUT" ] && [ "$waited" -lt $((WAIT_SECONDS * 10)) ]; do
  sleep 0.1
  waited=$((waited + 1))
done
RESULT=nothing
[ -s "$OUT" ] && RESULT=$(cat "$OUT")
if [ -s "$OUT.t" ]; then
  echo "arrived after $(python3 -I -c 'import sys; print(int((float(sys.argv[2]) - float(sys.argv[1])) * 1000))' "$T_START" "$(cat "$OUT.t")") ms" >&2
fi
[ -z "${GATE_DEBUG:-}" ] || echo "raw first bytes: $(cat "$OUT.raw" 2>/dev/null || echo none)" >&2

cleanup
if [ -n "$CLEANUP_PROBLEM" ]; then
  echo "cleanup: failed:$CLEANUP_PROBLEM" >&2
  echo "cleanup: failed:$CLEANUP_PROBLEM"
  exit 1
fi
echo "cleanup: ok (own registration removed, folder removed, handler still $HANDLER_BEFORE)" >&2
echo "received: $RESULT"
