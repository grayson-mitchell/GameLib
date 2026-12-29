---
phase: quick-batch-261229-c3d
reviewed: 2026-12-28T21:58:51Z
depth: deep
files_reviewed: 25
files_reviewed_list:
  - src-tauri/crates/gamelib-app/src/install_follow_up.rs
  - src-tauri/crates/gamelib-app/src/lib.rs
  - src-tauri/crates/gamelib-launch/src/runner/call_runner.rs
  - src-tauri/crates/gamelib-launch/src/runner/mod.rs
  - src-tauri/crates/gamelib-launch/src/runner/redact.rs
  - src-tauri/crates/gamelib-launch/src/runner/runner_log.rs
  - src-tauri/crates/gamelib-launch/src/runner/stream.rs
  - src-tauri/crates/gamelib-legendary/src/runner.rs
  - src-tauri/crates/gamelib-nile/src/runner.rs
  - src-tauri/crates/gamelib-shortcuts/src/add.rs
  - src-tauri/crates/gamelib-shortcuts/src/icons.rs
  - src-tauri/crates/gamelib-shortcuts/src/windows/icon.rs
  - src-tauri/crates/gamelib-steamcm/src/macowned.rs
  - src-tauri/crates/gamelib-steamcm/src/refresh/mod.rs
  - src-tauri/crates/gamelib-steamcm/src/refresh/owned_demos.rs
  - src-tauri/crates/gamelib-steamlib/src/mac_arch.rs
  - src-tauri/crates/gamelib-steamlib/src/reconcile.rs
  - src-tauri/crates/gamelib-steamlib/src/refresh.rs
  - src-tauri/crates/gamelib-steamsvc/src/refresh.rs
  - src-tauri/crates/gamelib-steamsvc/src/refresh_inputs.rs
  - src-tauri/src/legendary_dispatch.rs
  - src-tauri/src/mac32_offers.rs
  - src-tauri/src/nile_dispatch.rs
  - src-tauri/src/steam_reconcile.rs
  - src-tauri/src/steamsvc_dispatch.rs
findings:
  critical: 0
  warning: 1
  info: 2
  total: 3
  necessity: 0
status: issues_found
---

# Quick tasks 261229-c3h and 261229-c3i: Code Review Report

**Reviewed:** 2026-12-28T21:58:51Z
**Depth:** deep
**Files Reviewed:** 25
**Status:** issues_found

## Summary

The diff `7127e32932..7fe4aacd21` over `src-tauri` and `src` was read against both plans. I found no blocker.
The one warning is that the new follow-up passes start fresh disk reads while earlier reads of a stalled Steam
library are still blocked, on a runtime with only 8 blocking threads.

Checked and found to hold, by reading the code:

- Follow-up waits hold no `Shutdown` registrant, end on the shutdown token and are bounded at 180 s.
- The reconcile guard is listed before the disk read, and `focus_diff.rs` has tests that need it.
- The `32` frame and report still go out when the entry is unchanged (`edit_existing` answers the entry).
- Metadata is dropped only for appIds that are both removed and in `goneAppIds`, and a Mac CM fallback drops none.
- Runner logs get only the lines the run writes about itself; `RunnerLogSink` forwards every `OutputSink` method.
- The GOG `.ico` path refuses an app name that is not a plain file name.

No necessity findings. This was a static review: no test, clippy or build was run.

## Narrative Findings (AI reviewer)

## Warnings

### WR2-01: Follow-up passes can fill the 8-thread blocking pool when a library root stalls

**File:** `src-tauri/crates/gamelib-app/src/install_follow_up.rs:116-146`
(with `src-tauri/crates/gamelib-steamlib/src/reconcile.rs:310-324` and
`src-tauri/crates/gamelib-steampoll/src/runtime.rs:15`)

**Issue:** `run_bounded` abandons a read after `RECONCILE_BOUND_MS` (10 s), but the `spawn_blocking` closure keeps
its thread until the OS call returns. The production owner runs on the steampoll runtime
(`steamlib_dispatch.rs:150`), built with `max_blocking_threads(8)`. `run_focus` ignores `PassSeen.complete` when
it schedules the next pass, so every follow-up starts another read of the same stalled root.

Scenario: a Steam library is on a network or FUSE mount that stops answering.

- Before this change, one focus blocked one thread.
- Now one focus makes passes at 0, 15, 30 and 60 s and blocks four. Two focuses fill the pool.
- If the uninstalling flag was seen before the stall, an incomplete pass keeps `flagged` true
  (`install_follow_up.rs:100`), so the run rechecks every 13 s until 180 s. One focus alone fills the pool.

Once it is full, later reads only queue. Every reconcile then ends at its 10 s bound with nothing read, so no
install badge is corrected until the stuck reads return. A hard mount may never return them. The boot resume
surface and anything else using blocking threads on that runtime queue behind them.

A mount that fails its reads after a while frees the threads, so only a truly hung read has the lasting effect.

**Fix:** Do not start a read of a source while an abandoned read of it is still running (keep an
`Arc<AtomicBool>` per source in the owner, cleared by the closure). A smaller change is to end the follow-up run
after a pass that hit the bound: carry `stalled: !reply.complete` in `PassSeen` and return from `run_focus` when
it is set. Keep this apart from `skipped`, where the read returned an error and holds no thread.

## Info

### IN2-01: A reconcile that fails now warns five times per focus

**File:** `src-tauri/crates/gamelib-app/src/install_follow_up.rs:124-145`

**Issue:** When the pass cannot run (no owner, roots not readable) `pass_now` answers `None`, and the run still
does all four follow-ups. When a root cannot be read, `reply.skipped` does the same. Each pass writes its own
warning (`refresh_install_state`, or "install-state scan of the ... root failed" at `reconcile.rs:648-653`). A
condition that lasts puts five identical lines in the uploadable `gamelib.log` for every window focus.

**Fix:** End the run when the focus pass itself failed, or log a repeated failure once per run. A focus pass
skipped because another pass was running must still be followed up, so `None` needs to say which case it is.

### IN2-02: A runner log is never rotated when logs are switched on during a session

**File:** `src-tauri/crates/gamelib-launch/src/runner/runner_log.rs:104-130`

**Issue:** `claim_rotation` runs only at boot and returns early when `disableLogs` is set. `over` reads the
setting on every run and always submits `rotate: false`. A user who starts with logs disabled and enables them
gets this session's lines appended to the last enabled session's `legendary.log` or `nile.log`.

**Fix:** Have the sink claim the rotation once per boot and per runner on its first write, if the boot did not
(a process-wide `AtomicBool` per runner).

## Not reviewed

- Items other than 261229-c3h and 261229-c3i (the other reviewer's `REVIEW.md`).
- Test files and golden fixtures, except the guard tests in `focus_diff.rs`, the changes to the nile
  `runner_stub.rs`, the new renderer test and the tests shown inside the reviewed source files.
- No tests, clippy, Windows or Linux compile, or live run.
- Whether real accounts hold licence packages with no `appids`. If they do, no metadata is ever dropped off
  macOS. The log line "Steam licence packages without contents" shows it.
- Whether the Mac helper's `GetSubscribedApps` includes family-shared apps.
- Whether Steam writes the uninstalling flag to disk.

---

_Reviewed: 2026-12-28T21:58:51Z_
_Reviewer: Claude (gsd-code-reviewer)_
_Depth: deep_

## Dispositions (orchestrator, 2026-12-29)

| Finding | Outcome | What was done |
| ------- | ------- | ------------- |
| WR2-01 | fixed | A pass whose read did not return in time ends that focus's run, so one focus holds one thread, as before this batch. Test seen failing first |
| IN2-01 | skipped | accepted: a read that failed can be a removal in progress, which is what the follow-ups are for; five lines per focus is the bound |
| IN2-02 | skipped | accepted: the lines are dated and land after the older ones; the next start rotates the file |
