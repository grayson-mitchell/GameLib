#!/usr/bin/env bash
# gate-coldlink-loop.sh -- measure the lost cold `gamelib://` link (98.5-17; 98.5-UAT gaps for items 63 and 57).
#
#   gate-coldlink-loop.sh loop [N]       N (default 8) cold ping links, one after another, against the parked packaged app
#   gate-coldlink-loop.sh safari         write the Safari test page into the session directory and print the steps
#   gate-coldlink-loop.sh claimants      read-only list of every GameLib copy that claims the `gamelib:` scheme with LaunchServices
#   gate-coldlink-loop.sh handler        read-only: the app macOS would open for a `gamelib:` link (path first), its version, parked or not
#   gate-coldlink-loop.sh arrange [--apply]  make the parked build the one copy that claims `gamelib:` (98.5-33); prints the plan, changes
#                                        nothing without --apply; --apply saves the claimant list and the present handler first
#   gate-coldlink-loop.sh restore [--apply] [--session DIR]  register the saved copies, make macOS forget the parked build, register
#                                        the saved handler last (98.5-37); prints only, without --apply; --session reads the saved
#                                        list and handler from an earlier session instead of the current one
#   gate-coldlink-loop.sh classify LOG.. one class letter for the loop, from one archived per-run log slice per run
#   gate-coldlink-loop.sh self-test      classify canned logs; needs no app and no Keychain
#
# The three lines a delivered link leaves in gamelib.log (written by the diagnostic build):
#   "open-url event received:"       the shell's RunEvent::Opened arm (count and listener state, never the URL)
#   "on_open_url fired with"         the deep-link plugin called the registered listener
#   "link (OS deep link): started"   the link crate began handling it
# Class of a run (the loop's class is the letters of its lost runs, joined with "+"):
#   A  delivered: all three lines
#   B  lost, and the event arrived before the listener was registered (listener_registered=false)
#   C  lost, and the event arrived with the listener registered but `on_open_url` never fired
#   D  lost, and no open-url event at all (the shell booted: its boot line is present)
#   U  undetermined: a lost run without the diagnostic boot line (an old build, or the app never started), or the listener fired
#      and no link started
#
# `open -a "$GATE_APP"` pins the parked copy, so the loop tells "this process never got the event" (D) from "another copy took it":
# the Safari page and `claimants` cover the LaunchServices default. The script starts the app only through `open`, never signals
# a process: the operator closes the app with Cmd+Q.
#
# Registration: until 98.5-33 this script registered and unregistered nothing. `arrange --apply` and `restore --apply` now do, and
# only with --apply: one `lsregister -u PATH` or `lsregister -f PATH` per path, never the option that resets the whole database. No
# app is moved, renamed, opened, closed or deleted, and every unregistered path is in the list `arrange --apply` saved first, so
# `restore --apply` can register it again. Both are meant to be run only after the operator has agreed (98.5-34).
#
# Restore (98.5-37): the saved list holds the parked build, so registering every saved copy made the parked build the handler again
# (98.5-34). `restore` therefore registers the other saved copies, unregisters the parked build, and registers the saved handler
# last; when the saved handler is the parked build itself it is just registered. Opening the parked build registers it again, so a
# restore comes AFTER the last launch of the parked build. A new session has no saved list of its own: `--session DIR` names the
# session `arrange --apply` saved it in.
#
# Overrides (each optional): GATE_DIR, GAMELIB_LOG_DIR, GATE_APP, GATE_SHELL_PATTERN (the same names as gate-capture.sh).
set -euo pipefail

SCRIPT_DIR=$(cd "$(dirname "$0")" && pwd)

default_gate_dir() {
  local common
  common=$(git -C "$SCRIPT_DIR" rev-parse --path-format=absolute --git-common-dir)
  printf '%s/GameLib-98.5-gate' "$(dirname "$(dirname "$common")")"
}

if [ -z "${GATE_DIR:-}" ]; then
  GATE_DIR=$(default_gate_dir)
fi
LOG_DIR=${GAMELIB_LOG_DIR:-$HOME/Library/Logs/GameLib}
GATE_APP=${GATE_APP:-$GATE_DIR/GameLib.app}
SHELL_PATTERN=${GATE_SHELL_PATTERN:-'target/debug/gamelib-shell|GameLib\.app/Contents/MacOS/gamelib-shell'}
LSREGISTER=${LSREGISTER:-/System/Library/Frameworks/CoreServices.framework/Frameworks/LaunchServices.framework/Support/lsregister}

L_BOOT='deep-link plugin holds at listener registration:'
L_OPENED='open-url event received:'
L_FIRED='on_open_url fired with'
L_STARTED='link (OS deep link): started'

usage() {
  echo "usage: gate-coldlink-loop.sh loop [N] | safari | claimants | handler | arrange [--apply] | restore [--apply] [--session DIR] | classify LOG... | self-test" >&2
  exit 2
}

fail() {
  echo "gate-coldlink-loop: $1" >&2
  exit 2
}

session_dir() {
  local marker=$GATE_DIR/current-session dir
  [ -f "$marker" ] || fail "no session: $marker is missing (run 'gate-capture.sh start')"
  dir=$(cat "$marker")
  [ -n "$dir" ] && [ -d "$dir" ] || fail "the session directory named in $marker does not exist: $dir"
  printf '%s' "$dir"
}

# PIDs of running GameLib shells (same rule as gate-capture.sh: the reaper re-run and a wrapping shell are not the app).
find_shells() {
  local pid command_line comm
  for pid in $(pgrep -f "$SHELL_PATTERN" || true); do
    command_line=$(ps -o command= -p "$pid" 2>/dev/null || true)
    [ -n "$command_line" ] || continue
    case "$command_line" in
      *--gamelib-reaper*) continue ;;
    esac
    comm=$(ps -o comm= -p "$pid" 2>/dev/null || true)
    case "${comm##*/}" in
      sh | bash | zsh | -sh | -bash | -zsh) continue ;;
    esac
    printf '%s\n' "$pid"
  done
}

has_line() { # has_line NEEDLE FILE
  grep -qF -- "$1" "$2"
}

# The first line carrying NEEDLE with its leading timestamp cut off, or nothing.
first_line() { # first_line NEEDLE FILE
  local line
  line=$(grep -F -- "$1" "$2" | head -n 1 || true)
  printf '%s' "${line#*"$1"}"
}

# One run's class letter, from the slice of gamelib.log that run wrote.
run_letter() { # run_letter LOGFILE
  local f=$1 opened=0 fired=0 started=0 flags
  has_line "$L_OPENED" "$f" && opened=1
  has_line "$L_FIRED" "$f" && fired=1
  has_line "$L_STARTED" "$f" && started=1
  if [ "$opened" = 1 ] && [ "$fired" = 1 ] && [ "$started" = 1 ]; then
    printf 'A'
    return
  fi
  if ! has_line "$L_BOOT" "$f"; then
    printf 'U'
    return
  fi
  if [ "$opened" = 0 ]; then
    printf 'D'
    return
  fi
  flags=$(first_line "$L_OPENED" "$f")
  case "$flags" in
    *listener_registered=false*) printf 'B' ;;
    *listener_registered=true*)
      if [ "$fired" = 0 ]; then printf 'C'; else printf 'U'; fi
      ;;
    *) printf 'U' ;;
  esac
}

# The loop's class: A when every run is A, otherwise the distinct non-A letters joined with "+".
loop_class() { # loop_class LETTER...
  local letters='' l out=''
  for l in "$@"; do
    [ "$l" = A ] && continue
    case "$letters" in
      *"$l"*) ;;
      *) letters="$letters$l" ;;
    esac
  done
  if [ -z "$letters" ]; then
    printf 'A'
    return
  fi
  for l in $(printf '%s' "$letters" | fold -w1 | sort); do
    out="${out:+$out+}$l"
  done
  printf '%s' "$out"
}

yes_no() { if "$@"; then printf yes; else printf no; fi; }

run_row() { # run_row K LOGFILE
  local k=$1 f=$2 opened
  opened=$(first_line "$L_OPENED" "$f")
  printf 'run %s | opened=%s | fired=%s | started=%s | %s | class=%s\n' \
    "$k" "${opened:-no}" "$(yes_no has_line "$L_FIRED" "$f")" "$(yes_no has_line "$L_STARTED" "$f")" \
    "$(first_line "$L_BOOT" "$f" | sed 's/^ *//')" "$(run_letter "$f")"
}

cmd_classify() {
  local f letters=()
  [ "$#" -ge 1 ] || usage
  for f in "$@"; do
    [ -e "$f" ] || fail "no such log: $f"
    letters+=("$(run_letter "$f")")
    run_row "$f" "$f" >&2
  done
  loop_class "${letters[@]}"
  printf '\n'
}

# The inode of FILE, or 0 when it does not exist. The app renames gamelib.log to gamelib.log.old at each start, so a changed inode
# means the file now is the run's own log from its first line (98.5-17: an earlier version also read the renamed .old file, which
# put the previous run's lines into the next run's slice).
file_inode() {
  if [ -f "$1" ]; then stat -f %i "$1"; else printf 0; fi
}

file_size() {
  if [ -f "$1" ]; then wc -c <"$1" | tr -d ' '; else printf 0; fi
}

# What FILE gained since a run began: the whole file when it was replaced (inode changed) or shrank, otherwise the bytes past OFFSET.
slice_from() { # slice_from FILE OFFSET INODE
  local file=$1 off=$2 ino=$3
  [ -f "$file" ] || return 0
  if [ "$(file_inode "$file")" != "$ino" ] || [ "$(file_size "$file")" -lt "$off" ]; then
    cat "$file"
  else
    tail -c +"$((off + 1))" "$file"
  fi
}

# The run's slice of gamelib.log into DEST.
write_slice() { # write_slice OFFSET INODE DEST
  slice_from "$LOG_DIR/gamelib.log" "$1" "$2" >"$3"
}

wait_until_closed() {
  local waited=0
  while [ -n "$(find_shells)" ]; do
    sleep 2
    waited=$((waited + 2))
    if [ $((waited % 60)) -eq 0 ]; then
      echo "  still waiting for GameLib to quit (press Cmd+Q in it)..."
    fi
    [ "$waited" -le 900 ] || fail "GameLib is still running after 15 minutes; nothing more was measured"
  done
}

cmd_loop() {
  local n=${1:-8} k running session off ino waited slice letter lost=0
  local letters=()
  case "$n" in '' | *[!0-9]* | 0) fail "N must be a positive number, got '$n'" ;; esac
  session=$(session_dir)
  [ -d "$GATE_APP" ] || fail "the packaged app is missing: $GATE_APP"
  for k in $(seq 1 "$n"); do
    running=$(find_shells)
    if [ -n "$running" ]; then
      echo "gate-coldlink-loop: a GameLib instance is already running; close it first:" >&2
      for pid in $running; do ps -o pid=,command= -p "$pid" >&2 || true; done
      exit 2
    fi
    off=$(file_size "$LOG_DIR/gamelib.log")
    ino=$(file_inode "$LOG_DIR/gamelib.log")
    echo "=== cold link run $k of $n ==="
    open -a "$GATE_APP" "gamelib://ping?probe=cold-$k"
    waited=0
    while [ "$waited" -lt 30 ]; do
      if slice_from "$LOG_DIR/gamelib.log" "$off" "$ino" | grep -qF -- "$L_STARTED"; then break; fi
      sleep 1
      waited=$((waited + 1))
    done
    write_slice "$off" "$ino" "$session/coldlink-run-$k.slice.log"
    echo "so far (after ${waited}s):"
    run_row "$k" "$session/coldlink-run-$k.slice.log"
    echo "If a Keychain prompt is showing, answer it and wait for the GameLib window."
    echo "Then press Cmd+Q in GameLib, then reply done. This script continues by itself once GameLib has quit."
    wait_until_closed
    # The final row, after the app is gone, so a late line counts.
    write_slice "$off" "$ino" "$session/coldlink-run-$k.slice.log"
    for name in gamelib.log gamelib.log.old; do
      [ -f "$LOG_DIR/$name" ] || continue
      case "$name" in
        gamelib.log) cp -p "$LOG_DIR/$name" "$session/coldlink-run-$k.log" ;;
        *) cp -p "$LOG_DIR/$name" "$session/coldlink-run-$k.old.log" ;;
      esac
    done
    echo "final:"
    run_row "$k" "$session/coldlink-run-$k.slice.log"
    letter=$(run_letter "$session/coldlink-run-$k.slice.log")
    letters+=("$letter")
    if [ "$letter" != A ]; then
      lost=$((lost + 1))
      if [ "$lost" -ge 2 ]; then
        echo "Two runs were lost: that is the evidence needed, stopping after run $k."
        break
      fi
    fi
  done
  echo "=== loop done: ${#letters[@]} run(s), $lost lost ==="
  printf 'class: %s\n' "$(loop_class "${letters[@]}")"
  echo "slices: $session/coldlink-run-*.slice.log"
}

cmd_safari() {
  local session page
  session=$(session_dir)
  page=$session/coldlink-safari.html
  cat >"$page" <<'HTML'
<!doctype html>
<html lang="en">
<head><meta charset="utf-8"><title>GameLib cold link test</title></head>
<body>
<h1>GameLib cold link test</h1>
<p><a href="gamelib://ping?probe=safari-cold">cold link (click with GameLib closed)</a></p>
<p><a href="gamelib://ping?probe=safari-warm">warm link (click with GameLib open)</a></p>
<p><a href="gamelib://launch?appName=1829678475&amp;runner=gog">Endless Sky launch link (an installed game; click with GameLib closed, then open)</a></p>
</body>
</html>
HTML
  echo "test page: $page"
  cat <<EOF
Steps (the loop script is not needed for these; the LaunchServices default handler takes the link, not a pinned copy):
  1. Open the page in Safari:  open -a Safari "$page"
  2. With GameLib CLOSED, click the cold link and allow the prompt. Answer a Keychain prompt if one shows.
  3. Press Cmd+Q in GameLib, then reply done.
  4. Open GameLib normally. With it open, click the warm link in Safari and allow the prompt.
  5. Press Cmd+Q in GameLib, then reply done.
Read afterwards (gate-capture.sh after N archives the log): the "$L_OPENED", "$L_FIRED" and "$L_STARTED" lines for each click.
EOF
}

# "PATH (version V)" lines, sorted, for every bundle in an lsregister dump on stdin that claims the `gamelib:` scheme.
claimants_from_dump() {
  awk '
    /^-{20,}$/ { path = ""; ver = ""; next }
    /^path:/ && path == "" { path = $0; sub(/^path:[[:space:]]*/, "", path); sub(/[[:space:]]*\(0x[0-9a-f]+\)$/, "", path); next }
    /^versionString:/ && ver == "" { ver = $0; sub(/^versionString:[[:space:]]*/, "", ver); next }
    /^claimed schemes:/ && $0 ~ /(^|[[:space:]])gamelib:/ && path != "" { print path " (version " (ver == "" ? "unknown" : ver) ")" }
  ' | sort -u
}

cmd_claimants() {
  local session out
  session=$(session_dir)
  out=$session/lsregister-gamelib-claimants.txt
  [ -x "$LSREGISTER" ] || fail "lsregister is not at $LSREGISTER"
  # Read-only: -dump prints the registry, nothing is registered or unregistered. Only bundle paths and versions are kept.
  "$LSREGISTER" -dump 2>/dev/null | claimants_from_dump >"$out"
  echo "claimants written to $out:"
  cat "$out"
}

# The path of the app macOS would open for a `gamelib:` link, or nothing. A read-only NSWorkspace question: it registers nothing and
# opens nothing (98.5-33; the same query the planning session used).
query_handler_path() {
  osascript -l JavaScript -e 'ObjC.import("AppKit"); var u = $.NSWorkspace.sharedWorkspace.URLForApplicationToOpenURL($.NSURL.URLWithString("gamelib://ping")); u.isNil() ? "" : ObjC.unwrap(u.path)' 2>/dev/null || true
}

# What `handler` prints for an app path: the path alone on line 1, then its version, then whether it is the parked build.
handler_report() { # handler_report APP_PATH
  local app=$1 version parked=no
  [ -n "$app" ] || return 1
  version=$(defaults read "$app/Contents/Info" CFBundleShortVersionString 2>/dev/null || true)
  if [ -d "$GATE_APP" ] && [ "$(cd "$app" 2>/dev/null && pwd -P)" = "$(cd "$GATE_APP" && pwd -P)" ]; then
    parked=yes
  fi
  printf '%s\n' "$app"
  printf 'version: %s\n' "${version:-unknown}"
  printf 'parked build: %s\n' "$parked"
}

cmd_handler() {
  local app
  app=$(query_handler_path)
  [ -n "$app" ] || fail "macOS names no app for a gamelib: link"
  handler_report "$app"
}

# ---- arrange / restore (98.5-33) -------------------------------------------------------------------------------------------------
# The bundle path of each "PATH (version V)" line, one per line, each path once (the same bundle can be listed with two versions).
claimant_paths() { # claimant_paths LISTFILE
  sed -E 's/ \(version [^)]*\)$//' "$1" | awk '!seen[$0]++'
}

# What `arrange` does for a claimant list: one line per registration it would remove, then the one it would add.
arrange_plan() { # arrange_plan LISTFILE PARKED
  local list=$1 parked=$2 path
  while IFS= read -r path; do
    [ -n "$path" ] || continue
    [ "$path" = "$parked" ] && continue
    printf 'unregister %s\n' "$path"
  done < <(claimant_paths "$list")
  printf 'register   %s\n' "$parked"
}

print_handler() {
  local app
  app=$(query_handler_path)
  if [ -n "$app" ]; then handler_report "$app"; else echo "handler: macOS names no app for a gamelib: link"; fi
}

# arrange_run APPLY LISTFILE PARKED SESSION_DIR RUNNING_PIDS
# Without APPLY (0) it prints the plan and never calls the registration tool. With APPLY (1) it refuses when the parked build is
# missing, a GameLib is running or the list and the present handler cannot be saved; otherwise it saves them, then registers.
arrange_run() {
  local apply=$1 list=$2 parked=$3 session=$4 running=$5 path handler
  echo "arrange plan (the saved list is $session/arrange-saved-claimants.txt; no app is moved, renamed, opened, closed or deleted):"
  arrange_plan "$list" "$parked" | sed 's/^/  /'
  if [ "$apply" != 1 ]; then
    echo "nothing was changed (add --apply to do this)"
    return 0
  fi
  [ -d "$parked" ] || { echo "arrange refused: the parked build is missing: $parked" >&2; return 2; }
  [ -z "$running" ] || { echo "arrange refused: a GameLib is running (pid $(printf '%s' "$running" | tr '\n' ' ')); close it first" >&2; return 2; }
  [ -s "$list" ] || { echo "arrange refused: the claimant list is empty, so there is nothing to save" >&2; return 2; }
  handler=$(query_handler_path)
  if ! cp "$list" "$session/arrange-saved-claimants.txt" || ! printf '%s\n' "$handler" >"$session/arrange-saved-handler.txt" ||
    ! [ -s "$session/arrange-saved-claimants.txt" ]; then
    echo "arrange refused: the list could not be saved in $session" >&2
    return 2
  fi
  echo "saved: $session/arrange-saved-claimants.txt and $session/arrange-saved-handler.txt (handler was: ${handler:-none})"
  while IFS= read -r path; do
    [ -n "$path" ] || continue
    [ "$path" = "$parked" ] && continue
    "$LSREGISTER" -u "$path" >/dev/null 2>&1 || echo "  note: lsregister -u did not succeed for $path" >&2
  done < <(claimant_paths "$list")
  "$LSREGISTER" -f "$parked" >/dev/null 2>&1 || echo "  note: lsregister -f did not succeed for $parked" >&2
  print_handler
}

# What `restore` does: register every saved copy that still exists (not the parked build, not the saved handler), then forget the
# parked build, then register the saved handler last. When the saved handler is the parked build there is no unregister line.
restore_plan() { # restore_plan SAVED_LIST SAVED_HANDLER PARKED
  local list=$1 saved_handler=$2 parked=$3 path
  while IFS= read -r path; do
    [ -n "$path" ] || continue
    [ "$path" = "$saved_handler" ] && continue
    [ "$path" = "$parked" ] && continue
    [ -d "$path" ] || continue
    printf 'register %s\n' "$path"
  done < <(claimant_paths "$list")
  if [ -n "$parked" ] && [ "$parked" != "$saved_handler" ]; then printf 'unregister %s\n' "$parked"; fi
  if [ -n "$saved_handler" ] && [ -d "$saved_handler" ]; then printf 'register %s\n' "$saved_handler"; fi
}

# restore_run APPLY SESSION_DIR PARKED
restore_run() {
  local apply=$1 session=$2 parked=$3 list saved_handler line path now
  list=$session/arrange-saved-claimants.txt
  [ -s "$list" ] && [ -f "$session/arrange-saved-handler.txt" ] || {
    echo "restore: nothing was saved in $session (arrange --apply has not run), so there is nothing to restore" >&2
    return 2
  }
  saved_handler=$(cat "$session/arrange-saved-handler.txt")
  echo "restore plan:"
  restore_plan "$list" "$saved_handler" "$parked" | sed 's/^/  /'
  if [ "$apply" != 1 ]; then
    echo "nothing was changed (add --apply to do this)"
    return 0
  fi
  while IFS= read -r line; do
    case "$line" in
      "unregister "*)
        path=${line#unregister }
        "$LSREGISTER" -u "$path" >/dev/null 2>&1 || echo "  note: lsregister -u did not succeed for $path" >&2
        ;;
      *)
        path=${line#register }
        "$LSREGISTER" -f "$path" >/dev/null 2>&1 || echo "  note: lsregister -f did not succeed for $path" >&2
        ;;
    esac
  done < <(restore_plan "$list" "$saved_handler" "$parked")
  print_handler
  now=$(query_handler_path)
  if [ "$now" != "$saved_handler" ]; then
    echo "restore did not finish: the app that takes a gamelib: link is '${now:-none}', and it was '${saved_handler:-none}' before arrange; nothing else was tried" >&2
    return 1
  fi
  echo "restore: the handler is the saved one again ($saved_handler)"
}

# The current claimant list, saved to a temp file whose path is printed (the caller removes it).
claimant_list_tmp() {
  local tmp
  tmp=$(mktemp "${TMPDIR:-/tmp}/claimants.XXXXXX")
  "$LSREGISTER" -dump 2>/dev/null | claimants_from_dump >"$tmp"
  printf '%s' "$tmp"
}

parse_apply() { # parse_apply [--apply]  -> prints 1 or 0
  case "${1:-}" in
    '') printf 0 ;;
    --apply) printf 1 ;;
    *) usage ;;
  esac
}

cmd_arrange() {
  local apply tmp status running
  apply=$(parse_apply "${1:-}")
  [ -x "$LSREGISTER" ] || fail "lsregister is not at $LSREGISTER"
  tmp=$(claimant_list_tmp)
  running=$(find_shells)
  status=0
  arrange_run "$apply" "$tmp" "$GATE_APP" "$(session_dir)" "$running" || status=$?
  rm -f "$tmp"
  return "$status"
}

cmd_restore() {
  local apply=0 session=''
  while [ "$#" -gt 0 ]; do
    case "$1" in
      --apply) apply=1 ;;
      --session)
        [ "$#" -ge 2 ] || usage
        session=$2
        shift
        ;;
      *) usage ;;
    esac
    shift
  done
  [ -x "$LSREGISTER" ] || fail "lsregister is not at $LSREGISTER"
  if [ -n "$session" ]; then
    [ -d "$session" ] || fail "the session directory does not exist: $session"
  else
    session=$(session_dir)
  fi
  restore_run "$apply" "$session" "$GATE_APP"
}

self_test() {
  local dir fails=0 want got
  dir=$(mktemp -d)
  # shellcheck disable=SC2064
  trap "rm -rf '$dir'" EXIT
  boot="2026-12-22T10:00:00Z $L_BOOT current=none"
  printf '%s\n%s\n%s\n%s\n' "$boot" "t $L_OPENED urls=1 listener_registered=true setup_done=false uptime_ms=900" "t $L_FIRED 1 url(s)" "t $L_STARTED, cold=true" >"$dir/a.log"
  printf '%s\n%s\n' "t $L_BOOT current=1" "t $L_OPENED urls=1 listener_registered=false setup_done=false uptime_ms=40" >"$dir/b.log"
  printf '%s\n%s\n' "$boot" "t $L_OPENED urls=1 listener_registered=true setup_done=true uptime_ms=3000" >"$dir/c.log"
  printf '%s\n' "$boot" >"$dir/d.log"
  : >"$dir/u.log"
  for pair in a:A b:B c:C d:D u:U; do
    want=${pair#*:}
    got=$(run_letter "$dir/${pair%%:*}.log")
    if [ "$got" = "$want" ]; then
      echo "pass: ${pair%%:*}.log -> $got"
    else
      echo "FAIL: ${pair%%:*}.log wanted $want, got $got" >&2
      fails=$((fails + 1))
    fi
  done
  for pair in 'A A A:A' 'A B:B' 'B D B:B+D' 'C A D:C+D' 'U:U'; do
    # shellcheck disable=SC2086
    got=$(loop_class ${pair%%:*})
    want=${pair#*:}
    if [ "$got" = "$want" ]; then
      echo "pass: loop '${pair%%:*}' -> $got"
    else
      echo "FAIL: loop '${pair%%:*}' wanted $want, got $got" >&2
      fails=$((fails + 1))
    fi
  done
  got=$(cmd_classify "$dir/a.log" "$dir/b.log" 2>/dev/null)
  if [ "$got" = B ]; then echo "pass: classify a b -> B"; else
    echo "FAIL: classify a b wanted B, got $got" >&2
    fails=$((fails + 1))
  fi
  # Slicing: a rotated log (new inode, as the app's rename at start) yields only the new file; an appended log yields the tail.
  LOG_DIR=$dir
  printf 'run-one\n' >"$dir/gamelib.log"
  off=$(file_size "$dir/gamelib.log")
  ino=$(file_inode "$dir/gamelib.log")
  printf 'appended\n' >>"$dir/gamelib.log"
  write_slice "$off" "$ino" "$dir/s1"
  mv "$dir/gamelib.log" "$dir/gamelib.log.old"
  printf 'run-two-first\nrun-two-second\nrun-two-third\n' >"$dir/gamelib.log"
  write_slice "$off" "$ino" "$dir/s2"
  if [ "$(cat "$dir/s1")" = appended ] && ! grep -q 'run-one' "$dir/s2" && [ "$(wc -l <"$dir/s2" | tr -d ' ')" = 3 ]; then
    echo "pass: slice tail and rotated slice"
  else
    echo "FAIL: slicing (s1='$(cat "$dir/s1")', s2 lines=$(wc -l <"$dir/s2" | tr -d ' '))" >&2
    fails=$((fails + 1))
  fi
  # The handler report: path alone on line 1, then the version, then parked or not.
  mkdir -p "$dir/Fake.app/Contents" "$dir/Other.app/Contents"
  for a in Fake Other; do
    printf '<?xml version="1.0" encoding="UTF-8"?>\n<plist version="1.0"><dict><key>CFBundleShortVersionString</key><string>9.9.%s</string></dict></plist>\n' "${#a}" >"$dir/$a.app/Contents/Info.plist"
  done
  GATE_APP=$dir/Fake.app
  got=$(handler_report "$dir/Fake.app")
  want="$dir/Fake.app
version: 9.9.4
parked build: yes"
  if [ "$got" = "$want" ]; then echo "pass: handler report (parked)"; else
    echo "FAIL: handler report wanted '$want', got '$got'" >&2
    fails=$((fails + 1))
  fi
  got=$(handler_report "$dir/Other.app" | sed -n '1p;3p')
  want="$dir/Other.app
parked build: no"
  if [ "$got" = "$want" ]; then echo "pass: handler report (other copy)"; else
    echo "FAIL: handler report (other) wanted '$want', got '$got'" >&2
    fails=$((fails + 1))
  fi
  # arrange / restore with a canned claimant list and a stub in place of lsregister.
  printf '%s\n' "$dir/Fake.app (version 9.9.4)" "$dir/Other.app (version 9.9.5)" "$dir/Other.app (version 9.9.6)" "$dir/Gone.app (version 0.1)" >"$dir/claimants.txt"
  mkdir -p "$dir/session"
  stub=$dir/lsregister-stub
  printf '#!/bin/sh\necho "$@" >>"%s"\n' "$dir/stub-calls.txt" >"$stub"
  chmod +x "$stub"
  : >"$dir/stub-calls.txt"
  LSREGISTER=$stub
  got=$(arrange_plan "$dir/claimants.txt" "$dir/Fake.app")
  want="unregister $dir/Other.app
unregister $dir/Gone.app
register   $dir/Fake.app"
  if [ "$got" = "$want" ]; then echo "pass: arrange plan"; else
    echo "FAIL: arrange plan wanted '$want', got '$got'" >&2
    fails=$((fails + 1))
  fi
  arrange_run 0 "$dir/claimants.txt" "$dir/Fake.app" "$dir/session" "" >"$dir/arrange0.out" 2>&1
  restore_run 0 "$dir/session" "$dir/Fake.app" >/dev/null 2>&1 || true # nothing saved yet: refuses, still no call
  if [ ! -s "$dir/stub-calls.txt" ] && grep -q 'nothing was changed' "$dir/arrange0.out"; then echo "pass: without --apply the stub is never called"; else
    echo "FAIL: the stub was called without --apply: $(cat "$dir/stub-calls.txt")" >&2
    fails=$((fails + 1))
  fi
  rc=0
  arrange_run 1 "$dir/claimants.txt" "$dir/Fake.app" "$dir/session" "4242" >/dev/null 2>&1 || rc=$?
  if [ "$rc" = 2 ] && [ ! -s "$dir/stub-calls.txt" ] && [ ! -e "$dir/session/arrange-saved-claimants.txt" ]; then echo "pass: --apply refuses while a GameLib runs"; else
    echo "FAIL: --apply with a running GameLib: rc=$rc, calls: $(cat "$dir/stub-calls.txt")" >&2
    fails=$((fails + 1))
  fi
  rc=0
  arrange_run 1 "$dir/claimants.txt" "$dir/Missing.app" "$dir/session" "" >/dev/null 2>&1 || rc=$?
  if [ "$rc" = 2 ] && [ ! -s "$dir/stub-calls.txt" ]; then echo "pass: --apply refuses with the parked build missing"; else
    echo "FAIL: --apply with a missing parked build: rc=$rc" >&2
    fails=$((fails + 1))
  fi
  rc=0
  arrange_run 1 "$dir/claimants.txt" "$dir/Fake.app" "$dir/nosuchdir" "" >/dev/null 2>&1 || rc=$?
  if [ "$rc" = 2 ] && [ ! -s "$dir/stub-calls.txt" ]; then echo "pass: --apply refuses when the list cannot be saved"; else
    echo "FAIL: --apply with an unsavable list: rc=$rc" >&2
    fails=$((fails + 1))
  fi
  arrange_run 1 "$dir/claimants.txt" "$dir/Fake.app" "$dir/session" "" >/dev/null 2>&1
  want="-u $dir/Other.app
-u $dir/Gone.app
-f $dir/Fake.app"
  if [ "$(cat "$dir/stub-calls.txt")" = "$want" ] && [ -s "$dir/session/arrange-saved-claimants.txt" ] && [ -f "$dir/session/arrange-saved-handler.txt" ]; then
    echo "pass: --apply saves the list, then unregisters others one at a time and registers the parked build"
  else
    echo "FAIL: --apply calls were '$(cat "$dir/stub-calls.txt")'" >&2
    fails=$((fails + 1))
  fi
  # restore (98.5-37): a list with the parked build and three other copies, one of which is gone.
  mkdir -p "$dir/Third.app" "$dir/session2"
  printf '%s\n' "$dir/Fake.app (version 9.9.4)" "$dir/Other.app (version 9.9.5)" "$dir/Third.app (version 9.9.6)" "$dir/Gone.app (version 0.1)" >"$dir/session2/arrange-saved-claimants.txt"
  real_handler=$(query_handler_path)
  got=$(restore_plan "$dir/session2/arrange-saved-claimants.txt" "$dir/Other.app" "$dir/Fake.app")
  want="register $dir/Third.app
unregister $dir/Fake.app
register $dir/Other.app"
  if [ "$got" = "$want" ]; then echo "pass: restore plan (other copy, unregister the parked build, saved handler last)"; else
    echo "FAIL: restore plan wanted '$want', got '$got'" >&2
    fails=$((fails + 1))
  fi
  got=$(restore_plan "$dir/session2/arrange-saved-claimants.txt" "$dir/Fake.app" "$dir/Fake.app")
  want="register $dir/Other.app
register $dir/Third.app
register $dir/Fake.app"
  if [ "$got" = "$want" ]; then echo "pass: restore plan (the saved handler is the parked build)"; else
    echo "FAIL: restore plan (parked is the handler) wanted '$want', got '$got'" >&2
    fails=$((fails + 1))
  fi
  printf '%s\n' "$dir/Other.app" >"$dir/session2/arrange-saved-handler.txt"
  : >"$dir/stub-calls.txt"
  restore_run 0 "$dir/session2" "$dir/Fake.app" >/dev/null 2>&1
  if [ ! -s "$dir/stub-calls.txt" ]; then echo "pass: restore without --apply never calls the stub"; else
    echo "FAIL: restore called the stub without --apply" >&2
    fails=$((fails + 1))
  fi
  rc=0
  restore_run 1 "$dir/session2" "$dir/Fake.app" >"$dir/restore.out" 2>&1 || rc=$?
  want="-f $dir/Third.app
-u $dir/Fake.app
-f $dir/Other.app"
  if [ "$rc" = 1 ] && [ "$(cat "$dir/stub-calls.txt")" = "$want" ] && grep -q 'restore did not finish' "$dir/restore.out"; then
    echo "pass: restore --apply calls the stub in order and exits non-zero when the handler is not the saved one"
  else
    echo "FAIL: restore with a wrong handler: rc=$rc, calls: $(cat "$dir/stub-calls.txt")" >&2
    fails=$((fails + 1))
  fi
  if [ -n "$real_handler" ]; then
    printf '%s\n' "$real_handler" >"$dir/session2/arrange-saved-handler.txt"
    rc=0
    restore_run 1 "$dir/session2" "$dir/Fake.app" >/dev/null 2>&1 || rc=$?
    if [ "$rc" = 0 ]; then echo "pass: restore --apply succeeds when the handler is the saved one"; else
      echo "FAIL: restore with the matching handler did not succeed" >&2
      fails=$((fails + 1))
    fi
  fi
  rc=0
  (cmd_restore --session "$dir/no-such-session") >"$dir/nosession.out" 2>&1 || rc=$?
  if [ "$rc" = 2 ] && grep -q 'session directory does not exist' "$dir/nosession.out"; then echo "pass: restore --session with a missing directory fails with a sentence"; else
    echo "FAIL: restore --session with a missing directory: rc=$rc" >&2
    fails=$((fails + 1))
  fi
  [ "$fails" -eq 0 ] || exit 1
  echo "self-test: all cases passed"
}

[ "$#" -ge 1 ] || usage
command_name=$1
shift
case "$command_name" in
  loop) cmd_loop "$@" ;;
  safari) cmd_safari ;;
  claimants) cmd_claimants ;;
  handler) cmd_handler ;;
  arrange) cmd_arrange "$@" ;;
  restore) cmd_restore "$@" ;;
  classify) cmd_classify "$@" ;;
  self-test) self_test ;;
  *) usage ;;
esac
