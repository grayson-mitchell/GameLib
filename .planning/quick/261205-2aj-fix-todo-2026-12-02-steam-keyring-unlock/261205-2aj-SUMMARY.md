---
phase: quick-261205-2aj
plan: 01
status: complete
subsystem: steam-auth-trigger
tags: [steam, rust, goldens, cleanup, docs]
requires: []
provides:
  - "AuthTriggerState with two pieces of state (label + one-shot grant); note() -> ()"
  - "trigger/probe/signout goldens without the `unlocked` member"
  - "12 trigger cases renamed for what they test"
affects:
  - src-tauri/crates/gamelib-steamsvc
  - src-tauri/src/steamsvc_dispatch.rs
  - src/backend/storeManagers/steam (comments only)
tech-stack:
  added: []
  patterns:
    - "Goldens edited in place by a round-trip-guarded throwaway script when the TS recorder no longer exists"
key-files:
  created:
    - .planning/todos/completed/2026-12-02-steam-keyring-unlock-latch-has-no-reader.md
  modified:
    - src-tauri/crates/gamelib-steamsvc/src/trigger.rs
    - src-tauri/crates/gamelib-steamsvc/src/probe.rs
    - src-tauri/crates/gamelib-steamsvc/src/lib.rs
    - src-tauri/crates/gamelib-steamsvc/tests/golden_trigger.rs
    - src-tauri/crates/gamelib-steamsvc/tests/golden_probe.rs
    - src-tauri/crates/gamelib-steamsvc/tests/golden_signout.rs
    - src-tauri/crates/gamelib-steamsvc/tests/services.rs
    - src-tauri/src/steamsvc_dispatch.rs
    - src-tauri/crates/gamelib-steamsvc/tests/fixtures/golden/{trigger,probe,signout}/*.json (55 files; 12 trigger renames)
    - src/backend/__tests__/oracle/steamSvcTrigger.oracle.test.ts
    - src/backend/storeManagers/steam/games.ts
    - src/backend/storeManagers/steam/gameInstall.ts
    - src/backend/storeManagers/steam/gameLaunch.ts
    - src/backend/storeManagers/steam/library/index.ts
    - src/backend/storeManagers/steam/session/steamsvcShims.ts
    - src/backend/storeManagers/steam/session/authTriggerShim.ts
    - src/backend/sidecar/steamFlowRegistration.ts
decisions:
  - "D-01: delete the unread keyring-unlock latch; note() returns () (no production caller read the bool), goldens record returned: null"
  - "D-02: current_label stays 'most recent trigger noted' (startup included) and its docs now say so"
metrics:
  duration: "~11 min"
  completed: 2026-12-05
estimate:
  tokens: 90000
  tasks: 3
actuals:
  tokens: 25294
  tasks: 3
  commits: 4
plan_head_before: 21c6e82d7f8f8b0e5aa4c0af378b7ca7390e4de5
plan_head_after: 3373710c2501f8d7557ce4a76682baa2cf72b4c0
---

# Quick 261205-2aj: Delete the Steam auth trigger's unread keyring-unlock latch Summary

The Rust `AuthTriggerState` loses its sticky keyring-unlock latch (no reader since Phase 54). It now holds only the
label and the one-shot refresh logon grant, and `note()` returns `()`. 127 `unlocked` members came out of 55 goldens
and 20 `returned` flags became null, done in place because the TS recorder was deleted in 90-18. The 12
latch-named trigger cases were renamed. Seven TS comments that described a keyring gate were corrected, and the
todo is closed.

## Commits

| Task | Commit | Message |
| ---- | ------ | ------- |
| 1 | `b248fcb30` | refactor(quick-261205-2aj): delete the auth trigger's unread keyring-unlock latch |
| 2 | `6851f187f` | test(quick-261205-2aj): rename the trigger goldens named for the deleted latch |
| 3a | `75cdb9076` | docs(quick-261205-2aj): the TS trigger comments describe the label, not a gate |
| 3b | `3373710c2` | docs(quick-261205-2aj): close the keyring-unlock latch todo |

## Baselines (Step 0, measured at 21c6e82d7 on this Windows host)

Every baseline matched its annotation:
- `cargo test -p gamelib-steamsvc --no-fail-fast`: 173/0
- golden_trigger 1, golden_probe 2, golden_signout 7, services 5 (= 15)
- `--lib trigger::`: 7
- `gamelib-shell steamsvc_dispatch::`: 49

No TS original existed to re-record from: `steam/authTrigger.ts` was deleted in 90-18, so the goldens were edited in place.

## Verification (measured after)

### Task 1
- `cargo test -p gamelib-steamsvc --no-fail-fast`: **173/0** (expected 173/0)
- golden_trigger / golden_probe / golden_signout / services: **1 + 2 + 7 + 5 = 15 passed**, 0 failed
- `--lib trigger::`: **7 passed** (`a_named_non_steam_runner_never_arms_or_labels` and
  `the_label_follows_the_latest_note_and_the_boot_probe_grants_no_logon` are the renamed/replaced ones)
- `gamelib-shell steamsvc_dispatch::`: **49 passed**
- `cargo +1.99.1 clippy -p gamelib-steamsvc --all-targets -- -D warnings`: **exit 0**
- gamelib-shell clippy warnings in `steamsvc_dispatch.rs`: **0** (clippy itself succeeded)
- `cargo fmt -p gamelib-steamsvc --check`: **exit 0**. `rustfmt --edition 2021 --check src-tauri/src/steamsvc_dispatch.rs`: **exit 0**
- `is_unlocked` in src-tauri: **0** (was 15). `"unlocked"` in gamelib-steamsvc: **0** (was 131). Boolean
  `returned` in golden/trigger: **0** (was 20)
- Layout check: **"55 files, 0 off-layout"**
- Semantic diff vs 21c6e82d7: **"55 files, 0 differ from the base minus the latch"**
- MANIFEST.json x3 + signout/deltas.json `git diff --quiet`: **exit 0**
- Paths prettier would check: **0**, so this task has no prettier check. The .rs files have no prettier parser and the
  golden folders are prettier-ignored. cargo fmt and rustfmt are the formatter checks.
- The edit script printed `{"files":55,"keys":127,"flags":20,"wasTrue":10,"wasFalse":10,"changed":55}`. It was
  written to the session scratchpad and never committed.
- GUARD MUTATION 1: one `noteSteamAuthTrigger` step's `returned` set back to `true` (`trigger--note-login-unlocks`
  step 0). golden_trigger **FAILED** (0 passed, 1 failed) with a clear "the recording says" message. The file was
  restored.
- GUARD MUTATION 2: an `is_deliberate` helper with no caller was kept. clippy `-D warnings` failed with **exit 101**
  (`method is_deliberate is never used`). The code was restored.

### Task 2
- New stems on disk: **12**. `ls trigger | wc -l`: **41**
- Old names outside .planning: **0** (was 25)
- Staged numstat for trigger: **"12 12 12"**
- trigger MANIFEST.json unchanged: **exit 0**
- golden_trigger + golden_loader: **1 + 10 passed**
- Trigger oracle jest suite: **3 passed**
- `npx prettier --check` on the oracle: **exit 0**. `cargo fmt -p gamelib-steamsvc --check`: **exit 0**
- GUARD MUTATION 1: the case member was changed back to the old name with the file left as is. golden_loader
  **FAILED** (9 passed, 1 failed). Restored.
- GUARD MUTATION 2: an old id was left in CASE_IDS. The jest suite **FAILED to run** (exit 1: "Test suite failed to
  run", the harness throws while loading). Restored.

### Task 3
- Comment lines that still claim a gate: **0** (was 11)
- Changed lines that are not comments in the seven TS files: **0**
- GUARD MUTATION: changing the `'user-install'` argument gave **2**. Restored.
- `npx prettier --check` over the seven TS files: **exit 0**
- `graphify update .`: **exit 0**
- Todo moved: **0**. Resolution heading count: **1**. Resolution token check: **5**
- The todo move is committed as `docs(quick-261205-2aj)`: **1**
- `pnpm -s planning-gates`: **"12/12 planning gates passed."**
- Unrelated dirty files: **"2 / 0"**. Both are still dirty and neither was ever committed.

## Deviations from Plan

1. **[Minor wording] library/index.ts line 59.** The plan said lines 57-59 stay and only line 60 changes. But the
   clause after "not here;" begins at the end of line 59 ("this call never"), so line 59's last two words were
   rewrapped too. Line 59 now ends "this call only" and line 60 reads "sets the label (a 'startup' note arms no
   grant)." Only comment lines changed.
2. **[Minor wording] gameLaunch.ts.** The comment went from 3 lines to 4 to keep both the ensurePlatformsCaptured()
   clause and the label wording within the wrap width. Only comment lines changed.

No other deviations. The plan's HEAD-safety guidance refuses commits on `main`, but the orchestrator told this run to
commit on main in the primary checkout, with worktrees disabled, so the commits are on main.

## Known Stubs

None.

## Self-Check: PASSED

- FOUND: .planning/todos/completed/2026-12-02-steam-keyring-unlock-latch-has-no-reader.md (pending/ copy absent)
- FOUND commits: b248fcb30, 6851f187f, 75cdb9076, 3373710c2 (`git rev-list --count 21c6e82d7..HEAD` = 4)
