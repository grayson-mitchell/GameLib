---
status: awaiting_human_verify
trigger: '97.3 live gate G1: every Play of a bridged game ends with `the wine launcher of session N exited (code Some(1))`'
created: 2026-12-17
updated: 2026-12-17
---

## Current Focus

hypothesis: confirmed (see root_cause); fix applied and tested
next_action: re-run 97.3 gate item 1 live (Play Avernum 6 on the fixed build), with overlay off and on
bug_class: Bohrbug
reasoning_checkpoint:
  hypothesis: the session end runs in `spawn_blocking`, so the engine refuses its ops and the non-msync wineserver survives
    into the msync game spawn
  confirming_evidence:
    - unfixed production code over the real engine answered `wrong-thread` for resolve and reap, then the msync run exited 1
    - the same two wine runs with a `wineserver -k` between them exit 0 and 0
  falsification_test: the fixed production code runs all three ops and the msync run still exits 1
  fix_rationale: moves the call to the kind of thread the engine accepts, which is the kind the TS head used
  blind_spots: no live Play on the fixed build; the game-page probe race under Open
  candidate_causes:
    - 'code: thread the session end runs on'
    - 'environment: a second prober or a CrossOver that cannot be resolved (the second eliminated)'
  and_gate: yes, it needs a live non-msync wineserver and a session end that does not run; the fix removes the second

## Symptoms

expected: Play of Avernum 6 (206060) starts the game on the bridge
actual: wine launcher exits 1 about 1 s after the spawn, every attempt, overlay on and off
errors: '`no CrossOver install found, skipping wineserver -k` and `could not reap the bottle''s leftover processes` before each spawn'
reproduction: non-msync wine run in the bottle, then a `WINEMSYNC=1 WINEESYNC=1` run while its wineserver lingers
started: 97.3 cutover

## Evidence

- `cmd /c ver`, then msync `cmd /c ver` -> 1. Same with `wineserver -k` between the two -> 0.
- Throwaway test, unfixed production `ProdOverlaySteps::end_session_with` over real `gamelib_engine::dispatch_sync`, real
  bottle: `engine_cx_resolve_bin_dir:wrong-thread`, `engine_bottle_reap_survivors:wrong-thread`, then msync run -> 1.
- Pre-cutover TS (`launchOverlay.ts:404,428`, `drmLaunchSetup.ts:380`) reached the same code through
  `steambridge_bottle_stop` over rustInvoke, a plain worker thread.

## Eliminated

- CrossOver not installed or not resolvable: the warn line was printed for any resolve error, `wrong-thread` included.
- Known-fix, registry, DLL-override, winetricks steps as the source: they run through gamelib-wine with the launch's own
  settings, so they boot the server in the game's sync mode.
- Redists: their session end already runs under `off_runtime` (plain thread).

## Resolution

root_cause: three production ports wrap `bottle::stop::end_session_with` in `tokio::task::spawn_blocking`. A tokio blocking
pool thread has the runtime entered, and `gamelib_engine::dispatch_sync` answers `wrong-thread` there, so no
`wineserver -k` and no reap ever ran and the game met the demo-status probe's non-msync wineserver.
(`overlay/steps.rs:194`, `drm/steps.rs:252`, `drm/ports.rs:341`)
fix: `bottle::stop::end_session_with_off_runtime` runs the end on a plain OS thread and is what the three ports call. The
  session-end log lines now carry the engine's error word, and "no CrossOver install found" is printed only when the lookup
  ran and found none.
verification:
  - the three tests (`a_wineserver_end_awaited_on_the_heads_runtime_kills_and_reaps`,
    `the_setups_wineserver_ends_awaited_on_the_heads_runtime_kill_and_reap`,
    `the_stage_session_end_kills_only_the_apps_own_bottle_with_the_runners_wineserver`) failed before the fix with no op run,
    and pass after it
  - throwaway test over the fixed production code and the real bottle: resolve, kill and reap all ran, msync run -> 0
  - not proven here: Play of Avernum 6 in the live app
files_changed:
  - src-tauri/crates/gamelib-steambridge/src/bottle/stop.rs
  - src-tauri/crates/gamelib-steambridge/src/bottle/session_end.rs
  - src-tauri/crates/gamelib-steambridge/src/overlay/steps.rs
  - src-tauri/crates/gamelib-steambridge/src/drm/steps.rs
  - src-tauri/crates/gamelib-steambridge/src/drm/ports.rs

## Open

- A demo-status probe from the game page is not serialized with a launch. One still running at the session end is killed
  with its server (measured: probe exit 1), and one that boots its server between the end and the game spawn would bring
  the failure back (reasoned, not observed). The TS head had the same window.
- Why no test caught it: every test of these ports used an engine fake that answers on any thread. They now share
  `bottle::stop::shell_rule::ShellRuleEngine`, which refuses where the shell's engine refuses.
