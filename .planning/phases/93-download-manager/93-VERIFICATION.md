---
phase: 93-download-manager
verified: 2026-12-17T07:48:18Z
status: passed
score: 12/16 must-haves verified
covered_files:
  - ".planning/phases/93-download-manager/93-01-PLAN.md"
  - ".planning/phases/93-download-manager/93-01-SUMMARY.md"
  - ".planning/phases/93-download-manager/93-02-PLAN.md"
  - ".planning/phases/93-download-manager/93-02-SUMMARY.md"
  - ".planning/phases/93-download-manager/93-03-PLAN.md"
  - ".planning/phases/93-download-manager/93-03-SUMMARY.md"
  - ".planning/phases/93-download-manager/93-04-PLAN.md"
  - ".planning/phases/93-download-manager/93-04-SUMMARY.md"
  - ".planning/phases/93-download-manager/93-05-PLAN.md"
  - ".planning/phases/93-download-manager/93-05-SUMMARY.md"
  - ".planning/phases/93-download-manager/93-06-PLAN.md"
  - ".planning/phases/93-download-manager/93-06-SUMMARY.md"
  - ".planning/phases/93-download-manager/93-07-PLAN.md"
  - ".planning/phases/93-download-manager/93-07-SUMMARY.md"
  - ".planning/phases/93-download-manager/93-08-PLAN.md"
  - ".planning/phases/93-download-manager/93-08-SUMMARY.md"
  - ".planning/phases/93-download-manager/93-09-PLAN.md"
  - ".planning/phases/93-download-manager/93-09-SUMMARY.md"
  - ".planning/phases/93-download-manager/93-10-PLAN.md"
  - ".planning/phases/93-download-manager/93-10-SUMMARY.md"
  - ".planning/phases/93-download-manager/93-11-PLAN.md"
  - ".planning/phases/93-download-manager/93-11-SUMMARY.md"
  - ".planning/phases/93-download-manager/93-12-PLAN.md"
  - ".planning/phases/93-download-manager/93-12-SUMMARY.md"
  - ".planning/phases/93-download-manager/93-13-PLAN.md"
  - ".planning/phases/93-download-manager/93-13-SUMMARY.md"
  - ".planning/phases/93-download-manager/93-14-PLAN.md"
  - ".planning/phases/93-download-manager/93-14-SUMMARY.md"
  - ".planning/phases/93-download-manager/93-15-PLAN.md"
  - ".planning/phases/93-download-manager/93-15-SUMMARY.md"
  - ".planning/phases/93-download-manager/93-16-PLAN.md"
  - ".planning/phases/93-download-manager/93-16-SUMMARY.md"
  - ".planning/phases/93-download-manager/93-17-PLAN.md"
  - ".planning/phases/93-download-manager/93-17-SUMMARY.md"
  - ".planning/phases/93-download-manager/93-18-PLAN.md"
  - ".planning/phases/93-download-manager/93-18-SUMMARY.md"
  - ".planning/phases/93-download-manager/93-19-PLAN.md"
  - ".planning/phases/93-download-manager/93-19-SUMMARY.md"
  - ".planning/phases/93-download-manager/93-20-PLAN.md"
  - ".planning/phases/93-download-manager/93-20-SUMMARY.md"
  - ".planning/phases/93-download-manager/93-21-PLAN.md"
  - ".planning/phases/93-download-manager/93-21-SUMMARY.md"
  - ".planning/phases/93-download-manager/93-22-PLAN.md"
  - ".planning/phases/93-download-manager/93-22-SUMMARY.md"
  - "package.json"
  - "src-tauri/crates/gamelib-downloads/Cargo.toml"
  - "src-tauri/crates/gamelib-downloads/src/actor.rs"
  - "src-tauri/crates/gamelib-downloads/src/element.rs"
  - "src-tauri/crates/gamelib-downloads/src/finished.rs"
  - "src-tauri/crates/gamelib-downloads/src/handle.rs"
  - "src-tauri/crates/gamelib-downloads/src/lib.rs"
  - "src-tauri/crates/gamelib-downloads/src/notify.rs"
  - "src-tauri/crates/gamelib-downloads/src/ports.rs"
  - "src-tauri/crates/gamelib-downloads/src/run.rs"
  - "src-tauri/crates/gamelib-downloads/src/store.rs"
  - "src-tauri/crates/gamelib-downloads/src/watchdog.rs"
  - "src-tauri/crates/gamelib-downloads/tests/golden_queue.rs"
  - "src-tauri/crates/gamelib-downloads/tests/golden_run.rs"
  - "src-tauri/crates/gamelib-downloads/tests/golden_store.rs"
  - "src-tauri/crates/gamelib-downloads/tests/golden_watchdog.rs"
  - "src-tauri/crates/gamelib-downloads/tests/regressions.rs"
  - "src-tauri/crates/gamelib-engine/src/install_observer.rs"
  - "src-tauri/crates/gamelib-gog/src/progress_sink.rs"
  - "src-tauri/crates/gamelib-i18n/src/plural.rs"
  - "src-tauri/src/downloads_dispatch.rs"
  - "src-tauri/src/downloads_handoff.rs"
  - "src-tauri/src/downloads_host.rs"
  - "src-tauri/src/downloads_launch_gate.rs"
  - "src-tauri/src/downloads_native.rs"
  - "src-tauri/src/downloads_runners.rs"
  - "src-tauri/src/downloads_runners/post_run.rs"
  - "src-tauri/src/downloads_steam.rs"
  - "src/backend/__tests__/downloadPortComplete.test.ts"
  - "src/backend/downloads/queueClient.ts"
  - "src/backend/downloads/updateElement.ts"
  - "src/backend/quitHandler.ts"
  - "src/backend/storeManagers/steam/downloadHandOff.ts"
covered_digest: "v4:sha256:75767b04265f806d375b54af2048eaf31e24144142d5c7f82ff7b821d8da4589"
behavior_unverified: 0
overrides_applied: 2
overrides:
  - must_have: "A GOG download paused after it reached a percent and resumed in a second run never reports a percent below the first run's last one to the observer"
    reason: "gogdl downloads partly written files again; the resumed run folds finished bytes back in and does not restart at 0. A clamp would misreport."
    accepted_by: "Grayson Mitchell"
    accepted_at: "2026-12-17T18:10:32Z"
  - must_have: "In a hand-off run the TS listener stops the game through the router's full stop(false) after the driver settles and before it reports"
    reason: "stop(false) ends a running game and a delegated wait; it is sent only where owed (cancelled, install mode, failed router or settle run)."
    accepted_by: "Grayson Mitchell"
    accepted_at: "2026-12-17T18:11:14Z"
behavior_unverified_items:
  - truth: "SC1: a download interrupted by quitting resumes after relaunch without restarting from zero"
    test: "Start a GOG (and an Epic) download, wait for real progress, note the percent and the bytes on disk, quit without pausing, reopen (live check 2 of the phase 93 live-checks todo)."
    expected: "The download restarts by itself about 5 s after frontendReady and finished files are not downloaded again. Record the displayed percent separately: see why_human."
    why_human: "Tests prove the queue side (quit keeps the head, Startup starts it). No test crosses a process boundary with a runner. From code reading, the GOG resume fold (`ResumeBaselines`, parse/progress.rs:156) is an in-memory HashMap, so after a relaunch the displayed GOG percent is computed against the remaining bytes and may open near 0% even though the bytes are kept. The todo's pass wording 'does not restart from 0%' does not tell these two apart."
human_verification:
  - test: "Live check 1 (D-09): pause a GOG or Epic download, quit, reopen, wait a minute, then Resume."
    expected: "Still paused and not started by itself; Resume continues the download."
    why_human: "Real app, real runner child, real relaunch. Owed to the Phase 98 gate."
  - test: "Live check 2 (D-09): quit mid-download and reopen; repeat with a native Steam install at the head."
    expected: "GOG/Epic restarts by itself and keeps its downloaded files; the Steam head stays queued and shows as resumable. Note the displayed percent separately from the bytes kept."
    why_human: "Behavior-unverified SC1 clause (see behavior_unverified_items)."
  - test: "Live check 3 (D-09): SIGSTOP the gogdl child with a second item queued, wait 8 minutes. Then press Install again on the stalled game (WR-02)."
    expected: "Stall error shown, stall log line written, next item starts. Record whether the retry of the same game runs or is refused as already running."
    why_human: "Real child process and kill behaviour. WR-02's fix stops the repeated abort only; a wedged run can still hold its abort-id claim."
  - test: "Live check 4 (D-09): install the new signed build over the previous one with finished entries and a queued item."
    expected: "Finished list and queue look the same."
    why_human: "Needs two signed builds."
  - test: "Live checks 5 and 6 plus bridge update-before-play (93-14, 93-17, 93-19)."
    expected: "A bridge auto-update finishing mid-play does not close the game; install, pause/resume and auto-update behave as before; 'Update now' queues and completes the update."
    why_human: "Rust and TS sides of the hand-off frames are tested separately; no test spawns both, and no live app run has been made."
  - test: "Live-check the cancel dialog (CR-02, CR-03)."
    expected: "'Delete Files' removes only the cancelled install; a cancelled update offers no 'Delete Files'."
    why_human: "Destructive UI path; unit-tested only."
  - test: "Push main (435 commits ahead of origin at verification time) and confirm the three-OS rust-test legs are green for gamelib-downloads and the shell."
    expected: "macOS, Linux and Windows legs replay the goldens and pass, apart from the four recorded shell reds."
    why_human: "D-08 and D-14 name three-OS CI as the closing gate and the Windows/Linux proof. It is configured but has not run on this code; only macOS results exist."
  - test: "Decide on 93-04's must-have 'a resumed run never reports a percent below the first run's last one'."
    expected: "Accept the narrowed truth (never restarts at 0; may dip where partly written files are re-downloaded) by adding the suggested override, or ask for a display clamp."
    why_human: "Literal wording is false on the committed real gogdl recording (23.48% then 18.96%). D-08 and SC1 are not violated by it. Accepting a deviation is a developer decision."
  - test: "Decide on 93-14's must-have that the hand-off listener calls stop(false) after the driver settles."
    expected: "Accept the narrowed rule (stop after a cancelled run, every install-mode run, and a failed router or settle run) by adding the suggested override."
    why_human: "Literal wording is unconditional and the code is deliberately not. D-17 says nothing about stop, so it is not contradicted; accepting a deviation is a developer decision."
  - test: "Review the plans' must-not statements (all recorded `status: unresolved`, no verification tier). unverified-prohibition - human review recommended."
    expected: "Developer resolves them. Non-authoritative verifier judgment: none was found violated on the items sampled (no direct remove_dir_all or kill in the shell adapters, no locale edits, goldens not re-recorded after the TS deletion, no rollback flag, update path not under the watchdog, user-pause flag not set by quit or offline)."
    why_human: "Judgment-tier prohibitions soft-gate to a human; a sample is not proof of every statement."
---

# Phase 93: Download manager Verification Report

**Phase Goal:** The download queue runs in Rust and keeps every behaviour users rely on.
**Verified:** 2026-12-17T07:48:18Z
**Status:** passed (human items closed 2026-12-27, see the last section; the report below is as first written)
**Re-verification:** No, initial verification
**Commit verified:** `84a3377822` on main

## Goal Achievement

### Observable Truths

| # | Truth | Status | Evidence |
|---|-------|--------|----------|
| 1 | SC1: pause and resume work, and a download interrupted by quitting resumes after relaunch without restarting from zero | PRESENT_BEHAVIOR_UNVERIFIED | Queue side passes: `fast_pause_resume`, `quit_resumes_on_startup`, `quit_settle_before_command_drain`, `quit_kill_only`, `quit_mark_with_full_channel`, `relaunch_offline_then_online`. "Without restarting from zero" across a relaunch has no test; see behavior_unverified_items |
| 2 | SC2: a stall is detected and recovered without wedging the queue (Steam and GOG regression scenarios) | VERIFIED | `watchdog.rs` wired in `run.rs:137`; `stall_records_error_and_starts_next`, `wedge_abort_blind_run`, `wedge_current_cleared_before_restart`, `heartbeat_never_rearms`, `trip_during_hand_off_sends_cancel`, `a_cancel_during_the_plan_build_settles_as_abort` all pass. Same-game retry caveat is WR-02 (warning) |
| 3 | SC3: finished list and persisted queue state survive restart | VERIFIED | `spawn_actor` loads `store/download-manager` before answering; atomic writes in `store.rs`; `unknown_keys_survive_a_save_and_a_reopen_in_place`, `persisted_pause`, golden store replay pass. Signed-upgrade check is owed live |
| 4 | SC4: TS download manager, `easydl` and their sidecar registrations are deleted | VERIFIED | `src/backend/downloadmanager/` absent; no `easydl` in package.json or pnpm-lock.yaml; `downloadPortComplete.test.ts` passes. Remaining TS is the queue client and the D-17 hand-off, scheduled for Phase 98 |
| 5 | The Rust actor is the only queue owner and is wired end to end (93-08, 93-17, 93-18) | VERIFIED | `main.rs:2098` install, `main.rs:1000` mark_quitting, `relay_commands.rs:162` startup latch, `engine_dispatch.rs:716` online edges, seven native channels in `native_router.rs`, four ops in `rust_dispatch.rs:487-491`, `quitHandler.ts:266` |
| 6 | TS goldens replay in Rust with deltas recorded (93-01, 93-06, 93-07, 93-11, 93-13) | VERIFIED | `cargo test -p gamelib-downloads`: 113 passed, 0 failed, 0 ignored; manifests at floor (29, 24, 15, 22). Only `deltas.json` changed under the golden root after the TS deletion |
| 7 | A user pause persists; quit and offline pauses do not (D-01, D-02, 93-16) | VERIFIED | `pause(by_user)` in `actor.rs:924`; `persisted_pause`, `pause_persisted_head_before_start`, `relaunch_offline_then_online` pass |
| 8 | A persisted Steam head is offered for resume and never auto-started on relaunch (D-03) | VERIFIED | `actor.rs:664`; `startup_steam_head`, `relaunch_offline_steam_head_deferred` pass |
| 9 | Cancel reaches every runner and deletes only what a cancelled install owns (93-10, 93-12, CR-02, CR-03) | VERIFIED | Scoped shell tests `downloads_`: 166 passed, 0 failed, including early-cancel, per-store cancel, `a_cancel_delete_of_anything_but_an_install_deletes_nothing` |
| 10 | Bridge-routed runs go through the temporary hand-off with cancel, stall trip and sidecar-death handling (D-17, 93-14) | VERIFIED | `downloads_handoff.rs` tests and `downloadHandOff.test.ts` pass (each side separately; live owed) |
| 11 | CLDR plurals render the stall reason as i18next does (93-03) | VERIFIED | `cargo test -p gamelib-i18n --test plural`: 5 passed; `run.rs:349` uses `t_count` |
| 12 | Post-run steps, the Rust bridge launch gate, and the owed live checks are in place (93-15, 93-19, 93-20) | VERIFIED | Artifacts and key links verified; launch-gate tests incl. `update_now_reaches_the_queue_through_the_enqueue_arm` pass; todo exists with the four D-09 checks |
| 13 | 93-04: a resumed GOG run never reports a percent below the first run's last one | UNCERTAIN | True only in the synthetic exact-resume test. On the committed real recording the first run ends at 23.48% and the resumed run opens at 18.96% (both tests pass, the second pins the dip). Developer decision |
| 14 | 93-14: the hand-off listener calls `stop(false)` after the driver settles | UNCERTAIN | Narrowed by `owesStop` (`downloadHandOff.ts:140`). D-17 does not mention stop, so D-17 is not contradicted, and the deleted TS queue stopped only on a failed external install or a pause/cancel, so an unconditional stop would have been a regression. Literal plan wording not met. Developer decision |
| 15 | Windows and Linux are proven by golden replay on three-OS CI (D-08, D-14, 93-11) | UNCERTAIN | CI is configured, but main is 435 commits ahead of origin: this code has not run on any CI leg |
| 16 | The process-wide install observer feeds the watchdog from every runner (93-04, 93-08, 93-22) | VERIFIED | `install_observer::set` at `downloads_dispatch.rs:119`; taps verified by key-link checks; watchdog golden and sink tests pass |

**Score:** 12/16 truths verified (1 present, behavior-unverified; 3 uncertain)

### Suggested overrides (rows 13 and 14 look intentional)

```yaml
overrides:
  - must_have: "A GOG download paused after it reached a percent and resumed in a second run never reports a percent below the first run's last one to the observer"
    reason: "gogdl downloads partly written files again; the resumed run folds finished bytes back in and does not restart at 0. A clamp would misreport."
    accepted_by: "{name}"
    accepted_at: "{ISO timestamp}"
  - must_have: "In a hand-off run the TS listener stops the game through the router's full stop(false) after the driver settles and before it reports"
    reason: "stop(false) ends a running game and a delegated wait; it is sent only where owed (cancelled, install mode, failed router or settle run)."
    accepted_by: "{name}"
    accepted_at: "{ISO timestamp}"
```

### Required Artifacts and Key Links

`verify.artifacts` and `verify.key-links` were run on all 22 plans. All pass except 93-01's `harness.ts` artifact and the oracle-harness links of 93-01 and 93-06, which point at files 93-21 deleted on purpose (SC4). No unexpected missing, stub or unwired artifact.

### Data-Flow Trace (Level 4)

| Artifact | Data | Source | Status |
|----------|------|--------|--------|
| Download Manager screen (renderer unchanged) | queue, finished, state | actor `QueueSnapshot` and `changedDMQueueInformation`, loaded from and persisted to `store/download-manager` | FLOWING |
| Watchdog | progress and awaiting-user | runner sinks and shell bus tap through `install_observer`, to `Command::Progress` / `AwaitingUser`, to the run's channel | FLOWING |

### Behavioral Spot-Checks

| Behavior | Command | Result | Status |
|----------|---------|--------|--------|
| Queue, goldens, regressions | `cargo test -p gamelib-downloads` | 113 passed, 0 failed | PASS |
| GOG resume fold | `cargo test -p gamelib-gog --lib progress_sink` | 6 passed, 0 failed | PASS |
| Shell queue adapters | `cargo test --bin gamelib-shell downloads_` | 166 passed, 0 failed | PASS |
| Plural parity | `cargo test -p gamelib-i18n --test plural` | 5 passed, 0 failed | PASS |
| Delete gate and hand-off listener | `npx jest` on the two files | 83 passed, 0 failed | PASS |
| DI ceilings (was red in deferred-items.md) | `pnpm backend-di-ceilings` | PASS | PASS |

The full workspace suites were not re-run; the orchestrator's run on this main is the source for those.

### Probe Execution

No probes are declared for this phase.

### Requirements Coverage

| Requirement | Source Plans | Description | Status | Evidence |
|-------------|-------------|-------------|--------|----------|
| STO-04 | 93-01 .. 93-22 (all 22) | The download queue keeps pause/resume, resume after quit and stall recovery | NEEDS HUMAN | Implementation and automated evidence present (truths 1-12, 16); resume after quit end to end is owed live. The only ID any plan declares; no orphaned IDs. Still `Pending` in `.planning/REQUIREMENTS-v0.11.md:85` |

### Test Quality Audit

No ignored tests in `gamelib-downloads` or `src-tauri/src/downloads_*`. Golden expectations were recorded from the TypeScript implementation before it was deleted (external oracle, not circular). Assertions are value-level and behavioral. No blocker.

### Decision Coverage

All trackable CONTEXT.md decisions are honored by shipped artifacts (17/17, non-blocking gate).

### Anti-Patterns Found

| File | Line | Pattern | Severity | Impact |
|------|------|---------|----------|--------|
| (phase diff) | - | TBD / FIXME / XXX in added lines | none found | - |
| `src-tauri/src/downloads_runners.rs` | 77-136 | WR-02 residual: a tripped run that never unwinds keeps its store's abort-id claim | Warning | Retrying the same game after a stall may be refused until the run ends or the app restarts. The queue itself moves on. Recorded in the live-checks todo |
| `src-tauri/crates/gamelib-downloads/src/actor.rs` | 202, 204 | WR-05 residual: `latest` and `queued` (and the abort registry) are keyed by app name only | Warning | Two stores' games with the same app name could interfere. The TS abort registry was name-keyed too, and D-05 prescribes an appName key. Recorded in the todo |
| `src-tauri/crates/gamelib-gog/src/parse/progress.rs` | 156 | Resume baselines are in memory only | Warning | Displayed GOG percent after a relaunch may open near 0% with bytes kept. Not listed in the todo as a known risk |
| `src/backend/sidecar/installFlowRegistration.ts` | 21 | Comment still names `initQueue()` / `installQueueElement()` | Info | Stale comment |

### Human Verification Required

See `human_verification` in the frontmatter (10 items): the live checks owed to the Phase 98 gate (D-09 plus the carried ones), the first three-OS CI run, two deviation decisions, and the unresolved must-not statements.

### Gaps Summary

No blocking gap found. The queue is implemented in Rust, wired, and the TypeScript queue is gone. What is not established: nothing has run in the live app, nothing has run on Linux or Windows CI for this code, and two plan-level must-haves were deliberately narrowed during execution and need a developer's acceptance.

---

_Verified: 2026-12-17T07:48:18Z_
_Verifier: Claude (gsd-verifier)_

## Human items closed, 2026-12-27

The code was not verified again. The human items above were closed from later live runs, recorded in `93-UAT.md`:

- SC1, resume after a quit: `93-UAT.md` 1 and 98.5-UAT #26 (GOG restarted by itself with its files kept; the Steam head stayed queued and resumable).
- Pause over a restart, stall and retry: `93-UAT.md` 2 and 3.
- Upgrade between signed builds: 99-UAT #6, #24, #63. The operator accepted that a download paused by hand on 0.15.6 goes on by itself once.
- Bridge updates and the basic flows: 98.5-UAT #25, #26, #30.
- Three-OS CI: Rust test run 52013020459 on `93e5102dee`.
- The two narrowed must-haves and the must-not statements: accepted by the operator (`93-UAT.md` 8 to 10).

Not seen live: that a cancelled update offers no "Delete Files". Kept in todo `2026-12-27-cancelled-update-offers-no-delete-files-live-check.md`.
