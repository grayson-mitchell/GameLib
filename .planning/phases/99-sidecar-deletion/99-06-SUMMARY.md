---
phase: 99-sidecar-deletion
plan: 06
subsystem: infra
tags: [rust, tauri, tauri-plugin-updater, auto-update, shutdown]

requires:
  - phase: 99-sidecar-deletion
    provides: 99-03's gamelib_app::app_update (run_offer, AppUpdatePorts, skip_reason, offer_from) and its catalogue rows
provides:
  - GameLib checks its update feed once per start, offers a newer version in one box, and installs and restarts on Install
  - quit_native::end_work_for_update, the quit question and teardown without the exit, under the one QuitFlight
  - handle_exit runs once per process, also from the updater's Windows on_before_exit hook
affects: [99-22, 99-25, 99-14]

actuals:
  tokens: 13200
  tasks: 3
  commits: 4

commits: 4
plan_head_before: 93140453fa940a77ec7a5c497d91c8045382fd2e
plan_head_after: a5aa771e74aa8ab59733dac600943c9603cae314

tech-stack:
  added: []
  patterns:
    - "A plugin value that tests cannot build sits behind a small trait (UpdatePackage), so the shell's real ports run under a fake package"

key-files:
  created:
    - src-tauri/src/app_update_native.rs
  modified:
    - src-tauri/src/quit_native.rs
    - src-tauri/src/main.rs
    - src-tauri/src/frontend_ready_native.rs
    - src-tauri/src/downloads_dispatch.rs
  deleted: []

key-decisions:
  - "A failed update that leaves the app running frees the quit flight before the failure box, so the app stays quittable"
  - "No update box is shown once the app is exiting, and the one feed request is dropped by the shutdown token as well as by its 30 s bound"
  - "restart sets the relaunch latch as relaunchApp does, then calls AppOp::Relaunch on the app-update thread"

patterns-established:
  - "An update ends running work through end_work_for_update, never a second copy of the quit ports"

requirements-completed: [RET-02]

coverage:
  - id: D1
    description: "An accepted offer runs the question, download, quit question, install and relaunch in that order over the shell's own ports; refusals and failures end as run_offer says"
    requirement: RET-02
    verification:
      - kind: unit
        ref: "src-tauri/src/app_update_native.rs#an_accepted_update_asks_downloads_asks_to_quit_installs_and_relaunches (and the module's refusal and failure tests)"
        status: pass
    human_judgment: false
  - id: D2
    description: "The check is released by the first frontendReady, 15 s later, once, and not at all when the app exits during the wait"
    requirement: RET-02
    verification:
      - kind: unit
        ref: "src-tauri/src/app_update_native.rs#the_check_runs_once_fifteen_seconds_after_the_first_frontend_ready, #an_exit_during_the_wait_means_no_check"
        status: pass
    human_judgment: false
  - id: D3
    description: "The exit work runs once per process, and before the Windows installer ends the process"
    requirement: RET-02
    verification:
      - kind: unit
        ref: "src-tauri/src/app_update_native.rs#a_second_call_of_the_exit_entry_runs_no_exit_work, #handle_exit_claims_the_run_before_it_touches_anything, #the_windows_installer_hook_runs_the_exit_work_then_the_cleanup"
        status: pass
    human_judgment: true
    rationale: "The hook is pinned by source text; no Windows install has run it"
  - id: D4
    description: "The start is skipped for a development build, no-gui, a gamelib:// start argument, a setting that is off or unreadable, and on Linux without an existing AppImage"
    requirement: RET-02
    verification:
      - kind: unit
        ref: "src-tauri/src/app_update_native.rs#linux_checks_only_as_an_appimage_that_exists (and the other gate tests)"
        status: pass
    human_judgment: false
  - id: D5
    description: "A packaged GameLib asks the real feed, verifies, installs and comes back as the new version"
    requirement: RET-02
    verification: []
    human_judgment: true
    rationale: "No packaged build here; the real request, download, install and restart run in no test (99-25, then 99-22)"

duration: 25min
completed: 2026-12-23
status: complete
---

# Phase 99 Plan 06: Launch update check wired into the shell Summary

**GameLib's own updater is now called: one feed request per start, 15 s after the window is ready, one "Update available" box, and on Install a signed download, the quit question and teardown, install and restart.**

## Performance

- **Duration:** about 25 min
- **Completed:** 2026-12-23T08:26Z
- **Tasks:** 3 of 3
- **Files:** 5 (1 created, 4 modified, none deleted)

## Task Commits

1. **Task 1 (tracer): one start, one check, one offer** - `0599a25e5c` (feat)
2. **Task 2, RED: exit work an update causes** - `8547e0f8e9` (test)
3. **Task 2, GREEN: exit work once, before the Windows installer** - `846334452a` (feat)
4. **Task 3: gate facts per operating system** - `a5aa771e74` (feat)

## Verification

- Shell suite, with the one skip the plan names: 2176 passed, 0 failed, 2 ignored, 1 filtered out.
- `cargo clippy --bin gamelib-shell`, with and without `--tests`: nothing on the new or changed code. `cargo fmt --all --check`: clean.
- Task 1 tracer gate: its filters passed again after formatting (155 passed) before Task 2 started.
- Source gates (`tauriShellSource`, `shellLogCategoryOnly`, `quitTeardownWiring`, `shellDiagPersistence`): 360 passed, unedited.
- Full jest (ran by accident, an empty file list): 16061 passed, 8 failed, all in `meta/__tests__/msvcCallbackBaseLayout.test.ts`; that file alone passes 23 of 23. It reads no shell source.
- Removing the hook's `handle_exit(None)` turned `the_windows_installer_hook_runs_the_exit_work_then_the_cleanup` red; restored, it passed.
- `app_update_native::start` appears once in `main.rs`.

**RED evidence (Task 2):** three target tests failed on their assertions before the change (a second call ran the work, `handle_exit` claimed no run, the hook function was absent). `check tdd-red-evidence` has no adapter for `cargo test` output and was not run; this is a semantic assessment only. The other pins in that commit (plugin registered, no capability grant, no override, one install call) state properties that already held and passed at RED.

## Decisions Made

See `key-decisions`. `QuitShell::render` became the free function `render_text`, used by both the quit box and the update boxes.

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 2 - Missing critical] Exit during the check or a box**
- **Found during:** Task 1
- **Issue:** the check's thread holds a registrant, so a stalled request would hold an exit for its drain budget; a cancelled download would also raise a failure box into a closing app.
- **Fix:** the request is raced against the shutdown token; no box is shown once it is cancelled.
- **Committed in:** `0599a25e5c`

**2. [Rule 2 - Missing critical] Flight left claimed behind a failed update**
- **Found during:** Task 1
- **Issue:** holding the teardown guard to the end of the thread would drop every quit gesture while a failed update's box was open, and for good after a failed relaunch.
- **Fix:** the guard is dropped before the failure box unless work was ended, and when the relaunch fails.
- **Committed in:** `0599a25e5c`

**Total deviations:** 2 auto-fixed. No scope change.

Other differences from the plan text:
- `deep_link_diag.rs` and `deep_link_intake.rs` were already in `SHELL_SOURCE_FILES`; only `app_update_native.rs` was added.
- Cargo ran with the private `CARGO_TARGET_DIR` `GameLib-targets/99-06`.

## Wording and log lines against 99-UAT.md

No difference found: the box title, message and the "Not now" / "Install" buttons come from 99-03 unchanged, and `updater: up to date` and `updater: 0.16.1 offered` are as quoted. Lines the checklist does not quote:

- `updater: skipped (<reason>)`, also `WARN: updater: skipped (the connectivity owner is not running)`
- `updater: the check failed` (also for a version that is not well formed)
- `WARN: updater: the download failed`, `... ending the running work failed`, `... the install failed`, `... the restart failed`
- `WARN: updater: the question could not be asked`, `... the failure box could not be shown`, `... could not start the update thread`

## Known Stubs

None.

## Issues Encountered

- The registrant name `app-update-check`, which the plan gives, is already used by the game update check (`updates_native.rs`). Only an exit-deadline log line is ambiguous by it.

## Next Phase Readiness

- Not proven until 99-25: the plugin's request, download, signature check, install and restart in a packaged build, and the setting read at boot.
- The update box does not raise a hidden window (start in tray). Nothing tests what macOS shows then.

---
*Phase: 99-sidecar-deletion*
*Completed: 2026-12-23*

## Self-Check: PASSED
