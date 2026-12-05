---
created: 2026-12-05T12:00:00.000Z
title: "Steam Stop reports stopped when the grace runs out with an empty rescan, though the pid never exited"
area: steam
files:
  - src-tauri/crates/gamelib-steamlaunch/src/stop.rs (the grace end)
severity: medium
platform: any
ready: code
---

## Problem

A grace that runs out with an empty rescan still reports `stopped` and sends `done`, even though the signalled pid never exited (the rescan missed it). The Rust keeps it (D-18).

Source: 90.2-03 quirk 1; case `stop--posix-grace-rescan-empty-no-kill`. Filed by 90.2-27 (D-18: quirks are filed, never fixed in the port).

## Fix

Probe the signalled pids' stamps at the grace end rather than trusting the rescan, and report `failed` when one is alive; re-record the case.

## Resolution (quick 261205-dj5, 2026-12-05)

Closed by quick 261205-dj5 (commits 5362a8f4f for the RED replay and 743043ac3 for the fix).

- Change. In `stop.rs` `stop_inner`'s force step, a termed pid the rescan does not list, and which the grace never
  saw exit, gets one fresh stamp probe through `alive()`. One still alive with its first stamp is pushed to
  `missed`, and the stop answers `failed` with `pids [<missed>] still running after the grace, missing from the
  rescan`, joined with `; ` after the 261205-u22 `SIGKILL could not reach pids [..]` text when both apply.
  `after_bridge` is unchanged, so no `done` is sent unless a launch watch had shown Playing. The grace's
  `any_alive` closure became `probe_round(ctx, &termed, &mut gone)`: `Iterator::any` that also records which pids
  answered dead, so the probe count and order stay the TS's. No new signal, spawn, wait or registrant.
- Also fixed. The win32 case `stop--win32-taskkill-timeout-survivor-not-in-rescan` had the same shape (pid 42
  ignores the close request, 21 probes, a CIM rescan that lists nothing, `stopped` and `done`), so it has a delta
  too, matching this todo's `platform: any`.
- Decisions. A missed pid is reported, not killed: only a pid a fresh scan still finds under the folder with its
  first stamp is ever force-ended. Pids the grace saw gone are not re-probed, which keeps
  `stop--posix-one-survivor-killed` at its recorded 38 probes. Posix and win32 use one message, because the failure
  is the rescan's, not a signal's. The replay's probe model changed: in `golden_stop.rs` a stamp read of a pid the
  latest listing (`seed.bridge.spawns[k].scan`) does not show is a probe, answered with the pid's real liveness.
- Re-recorded. `steamLaunchStop.oracle.test.ts` was deleted in 90.2-25, so "re-record the case" is done by the two
  `stop/deltas.json` entries and their derivation in `expected_case` (`derive_missed_after_grace`), which reads the
  error's pid from the recorded termed minus the final listing, the probes as recorded plus one per missed pid, and
  drops the recorded `done` frame.
- Verified. RED at 5362a8f4f: exactly the two delta cases in problem lines, each `probes recorded 22, the Rust
  probed 21` plus outcome, emits and bus; `FAILED. 2 passed; 3 failed`; `deltas.json` 3 sorted keys; fmt and clippy
  clean. GREEN at 743043ac3: `golden stop: compared 35 floor 35`, `ok. 5 passed; 0 failed`; the crate
  `suites_ok=14 passed=121 failed=0`; `stop.rs` non-comment `Signal::` 2, `spawner.spawn` 1, the new error string
  1; fmt and clippy (`-D warnings`) clean. Mutations, each restored byte for byte with `git show HEAD:<path>`: M1
  (probe every missed pid, ignoring `gone`) failed `stop--posix-one-survivor-killed` on `probes recorded 38, the
  Rust probed 39`; M2 (no fresh probe) and M3 (the replay's HEAD scan-read rule) each failed both delta cases on
  `probes recorded 22, the Rust probed 21`.
- Not claimed. No live Stop on a Mac or on Windows.
