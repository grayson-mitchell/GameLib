---
status: awaiting_human_verify
trigger: '97.3 live gate G2: Cmd+Q one second into a bridged Play (219990) logged `exit finished in 471 ms` and left that bottle wineserver running'
created: 2026-12-17
updated: 2026-12-17
---

## Current Focus

hypothesis: confirmed and fixed (see Resolution)
next_action: live re-run of gate item 6 on the fixed build
bug_class: Bohrbug (timing window)
reasoning_checkpoint:
  hypothesis: the quit kills a `wine --demo-status` client between its fork of the bottle's wineserver and its first
    connection; wineserver arms its idle-exit timer only when its last client leaves, so that server never exits; and the
    quit's only `wineserver -k` is for bottles with a recorded session
  confirming_evidence:
    - unmodified `preflight_crossover` over `SpecProcRunner` on bottle 206060, future dropped at 60, 120 and 180 ms, each left
      a wineserver holding the bottle's lock 15 s later; dropped at 260 ms, none
    - a probe left to finish leaves a wineserver that exits by itself in about 4 s
    - '`session::stop::exit_stop` returns before any kill when the registry has no record'
  falsification_test: with a `-k` at quit for bottles whose probe was cut short, the same drop still leaves a server
  fix_rationale: nothing else will ever end that server, so the exit has to; tracking at the probe is the one seam the TCP
    arm, the DRM arm and the game page share
  blind_spots: a client of a later pre-launch step is covered by the same record, but was not reproduced by itself
  candidate_causes:
    - 'code: quit sweep keyed on session records'
    - 'environment: wineserver has no idle timer until its first client has come and gone'
  and_gate: yes, both. With either absent the server is ended (by the sweep, or by itself)

## Symptoms

expected: after a quit during a Play's preparation, no wineserver of the bridged session is in the process table
actual: wineserver pid 71299, ppid 1, started 22:56:28 in bottle GameLibSteamBridge-219990, alive minutes later
errors: none logged; no sweep line, `steam launch ops cancelled on sidecar EOF: 0`
reproduction: open the game page, press Play, Cmd+Q about 1 s later
started: 97.3 re-gate 2026-12-17

## Evidence

- Gate log: no demo-status line and no `uses engine` line between `bridge head [219990]: start` and the quit, so the head's
  own pre-flight was in flight and was dropped by the head's `select!` on the quit token. 219990 had been launched twice
  earlier in that GameLib session, so the page had a cached pre-flight and probed nothing.
- Real bottle 206060, `wine --demo-status` run to its end: the wineserver exits by itself about 4 s later.
- Same, probe SIGKILLed as its wineserver appears (0, 100 ms after; group kill, and leader-only kill as `kill_on_drop` does):
  the wineserver is still alive 25 to 75 s later, no client. Killed 400 or 900 ms after: it exits by itself in about 5 s. So
  the window is between the server's fork and the client's first connection.
- `wineserver -k` with `WINEPREFIX` set ends such a server, but takes 2.3 s (SIGINT is not acted on; `-k` escalates). The
  steambridge drain's `bound / 2` is 1.75 s, so routing it through that call would have cut the kill short.
- `fcntl(F_GETLK)` on `/tmp/.wine-<uid>/server-<dev>-<ino>/lock` answers the server's pid (71299 for 219990).

## Eliminated

## Resolution

root_cause: a quit kills `wine --demo-status` (spawned at `gamelib-engine/src/crossover/demo_status.rs`, dropped by the
  head's `select!` at `gamelib-steambridge/src/head/run.rs:300`) before it connects to the wineserver it forked; that server
  has no idle timer yet and never exits; `session::stop::exit_stop` (`stop.rs:266`) kills only bottles with a session record
fix: the engine context tracks probes and launch preparations per `GameLibSteamBridge-<appId>` bottle
  (`bottles/cut_short.rs`); a new `bridge-wineserver` exit drain runs `wineserver -k` in a bottle whose work was cut short and
  whose wineserver (by its lock) is not the one that served it before the work
verification:
  regression_test: `gamelib-engine/tests/quit_cut_short_wineserver.rs`, 5 failing against a no-op tracker, 11 passing after;
    shell wiring `steambridge_quit_wineserver_ends_the_server_of_a_preflight_cut_short` and a `tauriShellSource` gate
  real_bottle: production pre-flight on 206060 dropped at 60, 120, 180 ms, then the drain's calls; all three wineservers ended
    inside the drain budget (slowest 2.3 s) and none 15 s later; control without the sweep still serving after 15 s
  oracle_type: specified
  not_done: the live app on 219990 (gate item 6)
files_changed:
  - src-tauri/crates/gamelib-engine/src/bottles/cut_short.rs
  - src-tauri/crates/gamelib-engine/src/bottles/mod.rs
  - src-tauri/crates/gamelib-engine/src/ctx.rs
  - src-tauri/crates/gamelib-engine/src/crossover/demo_status.rs
  - src-tauri/crates/gamelib-engine/src/state/engine_state.rs
  - src-tauri/crates/gamelib-engine/tests/quit_cut_short_wineserver.rs
  - src-tauri/crates/gamelib-proc/src/probe.rs
  - src-tauri/src/main.rs
  - src-tauri/src/steambridge_dispatch.rs
  - src/backend/__tests__/tauriShellSource.test.ts
