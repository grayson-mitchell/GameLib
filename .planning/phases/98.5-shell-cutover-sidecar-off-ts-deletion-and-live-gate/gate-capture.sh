#!/usr/bin/env bash
# gate-capture.sh -- dual-sink evidence capture for the Phase 98.5 live gate
# (Section 3 of .claude/skills/spike-findings-gamelib/references/live-gate-contract-authoring.md).
#
#   gate-capture.sh start                  make the session directory, archive any existing gamelib.log
#   gate-capture.sh launch N dev|packaged  assert no app is running, delimit the transcript, print the command
#   gate-capture.sh probe N                while the app is up: list the shell's children
#                                          exit 0 = no node or sidecar child, 1 = one found, 2 = not exactly one shell
#   gate-capture.sh after N                after the app closed: archive gamelib.log as launch N
#   gate-capture.sh end                    closing inventory of the session directory
#
# Overrides (each optional): GATE_DIR, GAMELIB_LOG_DIR, GATE_APP, GATE_SHELL_PATTERN, GATE_SHELL_PID.
# It reads no secret, sends no signal to the app, and writes only under GATE_DIR.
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

usage() {
  echo "usage: gate-capture.sh start | launch N dev|packaged | probe N | after N | end" >&2
  exit 2
}

fail() {
  echo "gate-capture: $1" >&2
  exit 2
}

utc_now() {
  date -u +%Y-%m-%dT%H:%M:%SZ
}

need_ordinal() {
  case "${1:-}" in
    '' | *[!0-9]*) fail "the launch ordinal must be a number, got '${1:-}'" ;;
  esac
}

session_dir() {
  local marker=$GATE_DIR/current-session dir
  [ -f "$marker" ] || fail "no session: $marker is missing (run 'gate-capture.sh start')"
  dir=$(cat "$marker")
  [ -n "$dir" ] && [ -d "$dir" ] || fail "the session directory named in $marker does not exist: $dir"
  printf '%s' "$dir"
}

# PIDs of running GameLib shells. The SIGKILL reaper is the same binary re-run with
# --gamelib-reaper, and a shell whose command line merely mentions the pattern is not the app.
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

print_processes() {
  local pid
  for pid in $1; do
    ps -o pid=,command= -p "$pid" || true
  done
}

cmd_start() {
  local session name
  mkdir -p "$GATE_DIR"
  session=$GATE_DIR/gamelib-gate-$(date -u +%Y%m%dT%H%M%SZ)
  mkdir -m 700 "$session"
  for name in gamelib.log gamelib.log.old; do
    if [ -f "$LOG_DIR/$name" ]; then
      cp -p "$LOG_DIR/$name" "$session/$name"
    fi
  done
  printf '%s\n' "$session" >"$GATE_DIR/current-session"
  printf '%s\n' "$session"
}

cmd_launch() {
  local ordinal=${1:-} mode=${2:-} session running root
  need_ordinal "$ordinal"
  case "$mode" in
    dev | packaged) ;;
    *) usage ;;
  esac
  session=$(session_dir)
  running=$(find_shells)
  if [ -n "$running" ]; then
    echo "gate-capture: a GameLib instance is already running; close it first:" >&2
    print_processes "$running" >&2
    exit 2
  fi
  if [ "$mode" = packaged ] && [ ! -d "$GATE_APP" ]; then
    fail "the packaged app is missing: $GATE_APP"
  fi
  printf '=== GATE LAUNCH %s — %s ===\n' "$ordinal" "$(utc_now)" | tee -a "$session/terminal.log"
  if [ "$mode" = dev ]; then
    root=$(git -C "$SCRIPT_DIR" rev-parse --show-toplevel 2>/dev/null || true)
    echo "Run this one line in a terminal:"
    printf 'cd "%s" && pnpm tauri:dev 2>&1 | tee -a "%s/terminal.log"\n' "${root:-<the GameLib checkout>}" "$session"
  else
    echo "Run this one line in a terminal:"
    printf 'open -n "%s"\n' "$GATE_APP"
  fi
}

cmd_probe() {
  local ordinal=${1:-} session shells count pid children
  need_ordinal "$ordinal"
  session=$(session_dir)
  if [ -n "${GATE_SHELL_PID:-}" ]; then
    pid=$GATE_SHELL_PID
    kill -0 "$pid" 2>/dev/null || fail "GATE_SHELL_PID $pid is not running; nothing was measured"
  else
    shells=$(find_shells)
    count=$(printf '%s' "$shells" | grep -c . || true)
    if [ "$count" -ne 1 ]; then
      echo "gate-capture: expected exactly one running GameLib shell, found $count; nothing was measured" >&2
      print_processes "$shells" >&2
      exit 2
    fi
    pid=$shells
  fi
  children=$(pgrep -P "$pid" -l || true)
  {
    printf '=== PROBE %s — %s — shell pid %s ===\n' "$ordinal" "$(utc_now)" "$pid"
    printf 'shell: %s\n' "$(ps -o command= -p "$pid" 2>/dev/null || true)"
    printf '%s\n' "${children:-(no child processes)}"
  } | tee -a "$session/probe-$ordinal.txt"
  if printf '%s\n' "$children" | grep -qE '^[0-9]+ (node|gamelib-sidecar)'; then
    echo "verdict: a node or sidecar child IS running under the shell" | tee -a "$session/probe-$ordinal.txt"
    exit 1
  fi
  echo "verdict: no node or sidecar child under the shell" | tee -a "$session/probe-$ordinal.txt"
}

cmd_after() {
  local ordinal=${1:-} session target
  need_ordinal "$ordinal"
  session=$(session_dir)
  target=$session/gamelib-launch-$ordinal.log
  if [ -f "$LOG_DIR/gamelib.log" ]; then
    cp -p "$LOG_DIR/gamelib.log" "$target"
  else
    printf 'no gamelib.log in %s when launch %s was archived (%s)\n' "$LOG_DIR" "$ordinal" "$(utc_now)" >"$target"
  fi
  echo "archived: $target"
  # An app that relaunched itself has already rotated the first process's lines into .old.
  if [ -f "$LOG_DIR/gamelib.log.old" ]; then
    cp -p "$LOG_DIR/gamelib.log.old" "$session/gamelib-launch-$ordinal.old.log"
    echo "archived: $session/gamelib-launch-$ordinal.old.log"
  fi
}

cmd_end() {
  local session
  session=$(session_dir)
  echo "session: $session"
  ls -la "$session"
  wc -l "$session"/*
}

[ "$#" -ge 1 ] || usage
command_name=$1
shift
case "$command_name" in
  start) cmd_start ;;
  launch) cmd_launch "$@" ;;
  probe) cmd_probe "$@" ;;
  after) cmd_after "$@" ;;
  end) cmd_end ;;
  *) usage ;;
esac
