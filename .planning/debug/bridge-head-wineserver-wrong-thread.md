---
status: awaiting_human_verify
trigger: '97.3 live gate G1: every Play of a bridged game ends with `the wine launcher of session N exited (code Some(1))`'
created: 2026-12-17
updated: 2026-12-17
---

## Current Focus

hypothesis: both halves confirmed (see Resolution); both fixed and tested
next_action: none for the first fix (operator confirmed live on 19d91497a2 that Avernum 6 starts). The second fix (page probe)
  has not had a live Play yet; to see it, open the game page and press Play while its CrossOver probe is still running
bug_class: Bohrbug
reasoning_checkpoint:
  hypothesis: a non-msync wineserver booted by `wine --demo-status` is alive when the game's msync wine client starts, because
    (1) the launch's session end never ran and (2) once it did run, the game page's probe retries 2 s after being killed by it
  confirming_evidence:
    - (1) unfixed production code over the real engine answered `wrong-thread` for resolve and reap, then the msync run exited 1
    - (2) real bottle, fix (1) in place, kill during a page probe, a new wineserver was up 1971 ms later and the msync run exited 1
  falsification_test: with the fix for each in place, the same run still exits 1
  fix_rationale: (1) moves the call to the kind of thread the engine accepts; (2) takes away the page probe's right to run in
    a bottle that a launch or a running game has
  blind_spots: the bottled-Steam route has its own pre-flight and stop and was not changed
  candidate_causes:
    - 'code: thread the session end runs on'
    - 'code: page pre-flight retry rule, unserialized with a launch'
    - 'environment: CrossOver that cannot be resolved (eliminated)'
  and_gate: yes, it needs a live non-msync wineserver and nothing that ends or prevents it; each fix closes one way to that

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
- Throwaway test on 19d91497a2, production `get_engine_state` over `LiveProbes` and the real bottle, `wineserver -k` 500 ms
  into the page's probe: probe exited 1 at +648 ms, pre-flight logged `inconclusive, retrying once`, a new wineserver was up
  1971 ms after the kill with nothing else asking for one, msync `cmd /c ver` -> 1.
- Same test with `hold_page_probes` taken first: probe killed, hold taken in 2 ms, no wineserver in the 8 s after the kill,
  msync `cmd /c ver` -> 0.

## Eliminated

- CrossOver not installed or not resolvable: the warn line was printed for any resolve error, `wrong-thread` included.
- Known-fix, registry, DLL-override, winetricks steps as the source: they run through gamelib-wine with the launch's own
  settings, so they boot the server in the game's sync mode.
- Redists: their session end already runs under `off_runtime` (plain thread).

## Resolution

root_cause: |
  1. Three production ports wrapped `bottle::stop::end_session_with` in `tokio::task::spawn_blocking`. A tokio blocking pool
     thread has the runtime entered, and `gamelib_engine::dispatch_sync` answers `wrong-thread` there, so no `wineserver -k`
     and no reap ever ran. (`overlay/steps.rs:194`, `drm/steps.rs:252`, `drm/ports.rs:341`, at c41f258796)
  2. The game page's demo-status probe was not serialized with a launch. The session end kills a probe in flight, which
     reads as a nonzero exit, and the pre-flight's retry rule runs it again 2 s later, booting a new non-msync wineserver.
fix: |
  1. `bottle::stop::end_session_with_off_runtime` runs the end on a plain OS thread and is what the three ports call. The
     session-end log lines carry the engine's error word.
  2. `gamelib_engine::state::engine_state::hold_page_probes` cancels a bottle's page probe (child and retry) and refuses new
     ones. The launch head holds it for both arms until its body answers; after that the running-games ledger refuses them.
verification:
  - regression tests, each failing before its fix: one per session-end call site in gamelib-steambridge;
    `gamelib-engine/tests/page_probe_hold.rs`; `gamelib-steambridge/tests/head_page_probe_hold.rs` (TCP and DRM arms)
  - both reproduced on the real bottle before, and gone after
  - first fix confirmed live by the operator on 19d91497a2 (Avernum 6 starts, 2026-12-17)
files_changed:
  - src-tauri/crates/gamelib-steambridge/src/bottle/{stop,session_end}.rs
  - src-tauri/crates/gamelib-steambridge/src/overlay/steps.rs
  - src-tauri/crates/gamelib-steambridge/src/drm/{steps,ports}.rs
  - src-tauri/crates/gamelib-steambridge/src/head/{run,ports,prod}.rs
  - src-tauri/crates/gamelib-engine/src/state/engine_state.rs
  - src-tauri/crates/gamelib-engine/src/decision/preflight.rs
  - src-tauri/crates/gamelib-engine/src/crossover/demo_status.rs

## Why not caught

- Session end: every test of these ports used an engine fake that answers on any thread. They now share
  `bottle::stop::shell_rule::ShellRuleEngine`, which refuses where the shell's engine refuses.
- Page probe: the page's reads and the launch were each tested alone, never overlapped.
