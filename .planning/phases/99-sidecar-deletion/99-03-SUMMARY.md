---
phase: 99-sidecar-deletion
plan: 03
subsystem: infra
tags: [rust, tauri, updater, ports, tdd, i18n]

requires: []
provides:
  - 'gamelib_app::app_update: AppUpdatePorts, run_offer, skip_reason, offer_from and their types'
  - 'gamelib:box.update.* English copy (8 keys)'
affects: [99-06, 99-22, 99-25, app_update_native]

actuals:
  tokens: 8155
  tasks: 2
  commits: 4
plan_head_before: 9b501f1c060df58f797be9166a69d290b9a59db9
plan_head_after: f44adef1460939fb5469ffc939d01b5fc0341f83

tech-stack:
  added: []
  patterns:
    - 'Pure decision over a port trait with a recording fake, as gamelib_app::quit'

key-files:
  created:
    - src-tauri/crates/gamelib-app/src/app_update.rs
  modified:
    - src-tauri/crates/gamelib-app/src/lib.rs
    - public/locales/en/gamelib.json
    - meta/i18nCatalogPresenceBaseline.json

key-decisions:
  - 'GateFacts holds four booleans plus the setting as Option<bool>; the plan said five booleans, but it names only five skip conditions, one of which is the setting'
  - 'offer_from also refuses a version longer than 64 bytes, so a feed cannot fill the box'
  - 'An Err from ask_install is a silent no in run_offer (only ask_install is recorded); the shell logs its own box failure'
  - 'run_offer calls restart() itself when the install fails after running work was ended'

patterns-established:
  - 'A test reads the English catalogue and holds every default in the module equal to it, with no unused row under box.update'

requirements-completed: [RET-02]

coverage:
  - id: D1
    description: 'An accepted update runs ask, download, end the app work, install, restart in order'
    requirement: RET-02
    verification:
      - kind: unit
        ref: 'src-tauri/crates/gamelib-app/src/app_update.rs#an_accepted_update_runs_every_step_in_order, #an_accepted_update_with_games_ended_runs_the_same_steps'
        status: pass
    human_judgment: false
  - id: D2
    description: 'Every refusal and failed step leaves the app untouched, or restarts the old version only after work was ended'
    requirement: RET-02
    verification:
      - kind: unit
        ref: 'cargo test -p gamelib-app app_update (19 passed)'
        status: pass
    human_judgment: false
  - id: D3
    description: 'The start-up gate and the offer: when not to check, and which version is offered'
    requirement: RET-02
    verification:
      - kind: unit
        ref: 'app_update.rs#the_first_reason_to_skip_wins, #an_unreadable_setting_skips_the_check, #nothing_newer_is_no_offer, #a_malformed_version_is_not_offered'
        status: pass
    human_judgment: false
  - id: D4
    description: 'English wording of the update and failure boxes'
    requirement: RET-02
    verification:
      - kind: unit
        ref: 'app_update.rs#every_default_equals_the_english_catalogue'
        status: pass
    human_judgment: true
    rationale: 'The test proves defaults and catalogue agree, not that the sentences read well; the boxes are first seen live'

duration: 5min
completed: 2026-12-23
status: complete
---

# Phase 99 Plan 03: App update decision Summary

**The launch update's ask, download, end work, install, restart order is one pure function in `gamelib-app`, proved by recorded call lists over fake ports, with the start-up gate, version check and English copy.**

## Performance

- **Duration:** about 5 min
- **Started:** 2026-12-23T07:03:41Z
- **Completed:** 2026-12-23T07:09:00Z
- **Tasks:** 2
- **Files modified:** 4

## Accomplishments

- `run_offer` continues only on `UpdateAnswer::Install`, and reaches `install` only after `end_app_work` answered that the app may go (T-99-07, T-99-09).
- A failed download, work ending or install logs the raw error through `log_error` and shows a box with fixed text.
- `skip_reason` and `offer_from` decide whether to check and what to offer; only a well-formed version reaches the box (T-99-08).
- Eight `gamelib:box.update.*` keys, with 384 presence-baseline rows (8 keys by 48 locales).

## Task Commits

1. **Task 1 (tracer): the accepted order** - `70a32c29ff` (test), `9c88d16be3` (feat)
2. **Task 2: refusals, failures, gate, wording** - `c5a7fcc61b` (test), `f44adef146` (feat)

No refactor commit.

## TDD evidence

The classifier has no adapter for cargo's text output, so each RED run used libtest's own JUnit reporter on the built test
binary (`RUSTC_BOOTSTRAP=1 <binary> app_update -Z unstable-options --format junit`). The unchanged report went to
`check tdd-red-evidence`.

- **RED 1:** `an_accepted_update_runs_every_step_in_order`, 3 of 3 failing, `RED_EVIDENCE_OK`. The stub recorded no call, so
  the assertion failed on the planned order.
- **RED 2:** `a_failed_download_shows_the_failure_and_ends_nothing`, 10 of 19 failing, `RED_EVIDENCE_OK`. The target recorded
  `ask_install, download` without `log_error` and `show_failure`.
- The 9 tests that passed at RED 2 are the 3 from Task 1, 3 refusals Task 1's fail-closed `run_offer` already met, and 3
  negative cases that a stub answers trivially (`nothing_newer_is_no_offer`, `all_clear_means_check`,
  `a_malformed_version_is_not_offered`).

## Verification

- `cargo test -p gamelib-app`: 224 passed, 0 failed (19 of them `app_update`).
- `cargo fmt -p gamelib-app -- --check` and `cargo clippy -p gamelib-app --all-targets`: exit 0.
- `pnpm i18n --fail-on-update`, `pnpm lint-translations:gamelib` (0 hard failures), `pnpm i18n-churn-guard`,
  `npx prettier --check meta/i18nCatalogPresenceBaseline.json`: exit 0. `public/locales/` and `.rs` are not prettier targets.
- 9 jest suites that read the catalogues: 471 passed.
- `git grep -c "box.update\."` in the module: 11. No `Cargo.toml` or `Cargo.lock` change. No file deleted or moved.
- Tracer gate: the Task 1 `<verify>` was re-run after its commit and passed.

## Decisions Made

See `key-decisions` above.

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 2 - Missing Critical] Length bound on the offered version**
- **Found during:** Task 2
- **Issue:** the planned grammar allows a pre-release suffix of any length, so feed text could fill the question box.
- **Fix:** `offer_from` refuses a version over 64 bytes; covered in `a_malformed_version_is_not_offered`.
- **Committed in:** `f44adef146`

---

**Total deviations:** 1 auto-fixed (1 missing critical).
**Impact on plan:** none on scope. The plan's shared cargo target was replaced by the private one the dispatch gave.

## Issues Encountered

None.

## Notes for 99-06

- `log_error` receives one line that contains the raw error; route it through `shell_log_detail`.
- `ask_install` returning `Err` is not logged by `run_offer`.
- On `Stayed` and `Failed(..)` without a restart, the shell must release its quit flight.
- `RET-02` is not marked in REQUIREMENTS.md: sibling plans still declare it.

## User Setup Required

None.

## Next Phase Readiness

The module has no caller yet. 99-06 implements `AppUpdatePorts` in the shell.

## Self-Check: PASSED

- FOUND: `src-tauri/crates/gamelib-app/src/app_update.rs`
- FOUND: `70a32c29ff`, `9c88d16be3`, `c5a7fcc61b`, `f44adef146`
