---
phase: 93-download-manager
plan: 15
subsystem: downloads
tags: [rust, tauri, shortcuts, gog, legendary, nile, mac-arch]

requires:
  - phase: 93-10
    provides: ShellRunner and its Stores port
  - phase: 93-12
    provides: the Steam arm of ShellRunner (unchanged by this plan)
provides:
  - 'downloads_runners::post_run: after_done, PostRunPorts, ShellPostRunPorts'
  - 'gamelib_gog::boot::mac_arch::check_installed'
  - 'gog_dispatch::offer_windows_reinstall; gog_dispatch::production_probe is pub(crate)'
  - 'sideload_dispatch::shortcut_game takes the runner; sideload_dispatch::call_on_thread is pub(crate)'
affects: [93-17, 98]

actuals:
  tokens: 14105
  tasks: 3
  commits: 3
plan_head_before: 862c200897537291bfa90321112e7be444ba62a9
plan_head_after: 2c8a87a5916169818656414bfa38b0ea740ccb1e

tech-stack:
  added: []
  patterns:
    - 'post-run steps are started with their shutdown registrant taken before the spawn, after the outcome is decided, and are never awaited by the run'

key-files:
  created:
    - src-tauri/src/downloads_runners/post_run.rs
  modified:
    - src-tauri/src/downloads_runners.rs
    - src-tauri/src/sideload_dispatch.rs
    - src-tauri/src/gog_dispatch.rs
    - src-tauri/src/main.rs
    - src-tauri/crates/gamelib-gog/src/boot/mac_arch.rs
    - src-tauri/crates/gamelib-gog/src/progress_sink.rs

key-decisions:
  - 'The shortcuts add and the GOG arch check run concurrently in one post-run task under one `downloads-post-run` registrant; the exit token ends the task, and an add already on its thread keeps its own registrant'
  - "A failed add logs only the router's words: the dispatcher's error text can name a file"
  - 'check_installed holds the Mac guard itself, so both the sweep and the queue get it'

patterns-established:
  - 'ShellRunner::with_post_run (test only) injects recording PostRunPorts'

requirements-completed: [STO-04]

coverage:
  - id: D1
    description: 'A done GOG install, a done legendary install (not third-party managed) and a done nile install or update add shortcuts from the stored library entry, after the outcome'
    requirement: STO-04
    verification:
      - kind: unit
        ref: 'cargo test --bin gamelib-shell downloads_runners (39 passed)'
        status: pass
    human_judgment: false
  - id: D2
    description: 'A done native Mac GOG install is arch-checked through the sweep step; only a 32-bit verdict sends the existing gogMacArchVerdict hand-off'
    requirement: STO-04
    verification:
      - kind: unit
        ref: 'cargo test -p gamelib-gog --lib mac_arch (4 passed); cargo test --bin gamelib-shell gog_dispatch (56 passed)'
        status: pass
    human_judgment: false
  - id: D3
    description: 'End to end in the running app: shortcut files appear after a real queued install, and a real 32-bit build raises the Windows offer'
    requirement: STO-04
    verification: []
    human_judgment: true
    rationale: 'ShellRunner has no caller until the 93-17 cutover, so no live run can exercise this yet'

duration: 25min
completed: 2026-12-17
status: complete
---

# Phase 93 Plan 15: Post-install steps in Rust Summary

**The Rust download manager's runner now does what the gog, legendary and nile routers did after a finished run: shortcuts through `shortcuts_dispatch` and the GOG native-Mac arch check through the boot sweep's probe, started after the outcome and with no new sidecar frame.**

## Performance

- **Tasks:** 3
- **Files:** 7 (1 created, 6 modified)

## Accomplishments

- `post_run::after_done` runs off the run's path, holds `downloads-post-run` while it works and stops when the exit begins.
- GOG adds its Windows executable and, when an icon is drawn and the install ships none, the product API icon.
- `mac_arch::check_installed` is the sweep's per-title step, so the sweep and the queue cannot drift.
- `post_run_sends_no_frame` holds the module's only sidecar-bound call to `gog_dispatch::offer_windows_reinstall`.

## Task Commits

1. **Task 1: a done GOG install adds its shortcuts in Rust** - `fa119c17ee` (feat)
2. **Task 2: the GOG Mac arch check after a done install** - `fe03b34c8a` (feat)
3. **Task 3: legendary and nile shortcuts, no frame from the module** - `2c8a87a591` (feat)

## Decisions Made

- The entry (and legendary's `thirdPartyManagedApp`) is read after the install, where the TS router had read the game info before it. The plan asks for the stored info, and the install paths are only there afterwards.

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 3 - Blocking] `post_run.rs` listed in main.rs's shell source files**
- **Found during:** Task 1
- **Issue:** The plan says main.rs is not touched, but the carry-forward and `shell_source_files_names_every_shell_module_file` require every new shell `.rs` in `SHELL_SOURCE_FILES` and its `include_str!` list.
- **Fix:** Added the two lines.
- **Committed in:** `fa119c17ee`

**2. [Rule 3 - Blocking] Logging variant of the gog crate's test context**
- **Found during:** Task 2
- **Issue:** The `check_installed` unit tests assert the log line, and the crate's shared unit-test context had no way to take a log sink.
- **Fix:** Added `observed::ctx_logging` (test-only code) in `progress_sink.rs`.
- **Committed in:** `fe03b34c8a`

---

**Total deviations:** 2 auto-fixed (2 blocking). No scope change.

## Issues Encountered

- `Shutdown::drain` cancels the token, so the tests wait on recorded effects and call `drain` only where beginning the exit is harmless.
- Fresh-worktree build prep also needed main's gitignored `public/bin` copied in before the vite build would run.
- Cargo ran in the worktree's own target dir, per the dispatch brief, not the `GameLib-gate-target` the plan's `<verify>` blocks name.
- Full shell bin suite: 1670 passed, 4 failed, all four listed in `.planning/todos/pending/2026-12-17-three-shell-test-reds-left-by-97-3.md`. `npx jest src/backend/__tests__`: 5066 passed.

## User Setup Required

None - no external service configuration required.

## Next Phase Readiness

- 93-17 needs nothing extra for these steps: `ShellRunner::new()` already carries the production post-run ports.
- The `gogMacArchVerdict` listener stays in the sidecar (Phase 98); the queue's 32-bit offer depends on it.

## Self-Check: PASSED

- `src-tauri/src/downloads_runners/post_run.rs` exists; commits `fa119c17ee`, `fe03b34c8a`, `2c8a87a591` are ancestors of HEAD.
- All six acceptance greps from the three tasks hold.

---
*Phase: 93-download-manager*
*Completed: 2026-12-17*
