---
created: 2026-12-05T12:00:00.000Z
title: "Steam Stop counts an EPERM liveness probe as alive, then reports stopped when its SIGKILL fails"
area: steam
files:
  - src-tauri/crates/gamelib-steamlaunch/src/stop.rs
  - src-tauri/crates/gamelib-proc/src/kill_tree.rs (terminate_stamped_pids)
severity: medium
platform: any
ready: code
---

## Problem

A pid whose liveness probe answers EPERM waits out the whole grace as alive; its SIGKILL then fails with EPERM, yet the outcome is `stopped` with `killed: []` and `done` is sent. The Rust keeps the outcome (D-18); its stamped kill answers EPERM as `NotOurs`.

Source: 90.2-03 quirk 2; case `stop--posix-eperm-probe-counts-alive-then-kill-fails`. Filed by 90.2-27 (D-18: quirks are filed, never fixed in the port).

## Fix

Report a pid the kill could not reach as `failed` (not `stopped`), and re-record the case.

## Resolution (2026-12-05)

Fixed in quick 261205-u22 (fix commit `cd1867006`, `stop.rs` only). In `stop_inner`'s force step, a survivor the
rescan has just matched with its own stamp, whose SIGKILL (or `TerminateProcess` on win32) answers `NotOurs` or an
error, is now collected as unreached, and the stop ends as `failed` with the error `SIGKILL could not reach pids [...]`
(posix) or `could not force-end pids [...]` (win32). A partial force step is still `failed`: one survivor killed and
one refused answers `failed` naming only the refused pid, and the killed one is still logged in the
`ignored SIGTERM: SIGKILL pids [...]` line. A pid that exits between the rescan and the kill (`Gone`) is still
success. The stop sends no new signal: `ctx.kill.signal(` still appears twice, and the grace, its 21 probes and the
5000 ms settle are unchanged.

`done`: `after_bridge` is unchanged. A `failed` stop takes the existing path for every outcome that is not `stopped`:
`done` is sent only when the launch watch had shown Playing. The wire shape is the existing `{kind: 'failed', error}`,
which the strict `stopOutcome` union in `launchReplies.ts` already admitted, so there is no TS change.

"Re-record": the recorder `steamLaunchStop.oracle.test.ts` was deleted in 90.2-25 and
`steamLaunchPortComplete.test.ts` gates it as deleted, so the recording is kept as the TypeScript wrote it and
`stop/deltas.json` (the stop family's first) records the difference. The replay (`golden_stop.rs`, `expected_case`)
derives the expected step from the recording: the outcome becomes `failed` with the pid taken from the recorded
`signalErrors` SIGKILL entry, and the recorded `done` frame is dropped because the case seeds no launch watch.

Where this todo was not exact: the fix is in `stop.rs` only. `gamelib-proc`'s `terminate_stamped_pids`, named in
`files`, is not on this path (`stop.rs` signals through `StampedKill::signal`) and has no production caller; its own
force step still leaves a refused SIGKILL as `Terminated`, unchanged.

Evidence (run on macOS, `gamelib-steamlaunch` with `-j 2`). Before the fix, the replay failed with
`stop--posix-eperm-probe-counts-alive-then-kill-fails step 0 (stop): outcome recorded {"error":"SIGKILL could not reach pids [23175]","kind":"failed"}, the Rust answered {...,"killed":[],"kind":"stopped","termed":[23175]}`
plus an emits and a bus mismatch for the unwanted `done` frame. Two derived cases were added
(`a_partial_force_step_fails_the_stop_with_the_unreached_pid`, `a_refused_terminate_process_fails_the_win32_stop`);
gating the `failed` return on `killed.is_empty()` turned the partial case red
(`outcome recorded {"error":"SIGKILL could not reach pids [23176]","kind":"failed"}, the Rust answered {...,"killed":[23175],"kind":"stopped",...}`)
while the delta case and the win32 case stayed green, and the mutation was reverted. After: `golden_stop` is 5 passed,
0 failed, with `golden stop: compared 35 floor 35`; the whole crate is 123 passed, 0 failed across 14 test binaries (120 before the work); pinned clippy
(1.99.1) names nothing in `gamelib-steamlaunch`; `launchReplies.test.ts` is 198 passed, unchanged.

Not done here: the sibling todo `2026-12-05-steam-stop-eperm-sigterm-counts-as-no-process` stays pending, and its case
`stop--posix-eperm-term-only-pid-no-process` still replays as recorded. Owed, not run: a live Stop of a game GameLib
cannot signal, on any OS. The refusals in the tests come from the scripted world.
