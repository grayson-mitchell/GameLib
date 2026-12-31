---
phase: quick-261231-eq7
plan: 01
subsystem: verify
tags: [rust, tauri, react, notifications, i18n]
status: complete
actuals:
  tokens: 23935
  tasks: 3
  commits: 3
commits: 3
plan_head_before: 9d0d6d8d373de0e3c322751f96d8e689f6bdf938
plan_head_after: 0c28bb66fedd619a018a96ef3c0a428366d1f0cd
key-files:
  modified:
    - src-tauri/crates/gamelib-app/src/repair.rs
    - src-tauri/crates/gamelib-app/tests/golden_repair.rs
    - src-tauri/crates/gamelib-app/tests/fixtures/golden/repair/deltas.json
    - src-tauri/src/connectivity_native.rs
    - src-tauri/src/game_control_native.rs
    - src-tauri/src/app_lifecycle.rs
    - src-tauri/src/app_shell_native.rs
    - src-tauri/src/native_router.rs
    - src/frontend/screens/Game/GamePage/components/InstallTab/VersionRow.tsx
    - src/frontend/state/ActionOutcomeNotice.ts
    - src/common/types/ipc/native.ts
    - public/locales/*/translation.json
key-decisions:
  - "One rule for every Verify result: in app always, a system notification only while no GameLib window is in front, nothing for a stop"
  - "In front is asked at the moment of the announcement; Windows asks which process owns the foreground window"
  - "A new Verify result replaces the earlier in-app notice of the same game (app name and runner)"
requirements-completed: [QUICK-261231-eq7]
completed: 2026-12-31
duration: 17min
---

# Quick 261231-eq7: Verify results announced in one consistent place Summary

Every Verify ending but a stop now shows the in-app message, and also sends a system notification with the same words while
GameLib is not in front. A failure found with the connection down ends as `offline`.

## Commits

| Task | Commit | What |
| --- | --- | --- |
| 1 | `9190153ffe` | A failure with the connection down answers `offline`; one shared bounded look (`looks_offline_now`) |
| 2 | `64b7d579fb` | One announcement function, `AppOp::AppInFront`, two named golden departures |
| 3 | `0c28bb66fe` | The Version row pushes every result; `notify.error.reparing` removed from 47 catalogues |

## Verification

| Check | Result |
| --- | --- |
| `cargo test -p gamelib-app` | 272 passed |
| `cargo test -p gamelib-shell --bin gamelib-shell` | 2309 passed, 2 ignored |
| `cargo test -p gamelib-i18n` | passed |
| clippy `-D warnings` (gamelib-app, gamelib-shell, all targets), cargo fmt | clean |
| clippy for `x86_64-pc-windows-gnu` (gamelib-shell) | clean |
| Frontend jest (4 named files) | 249 passed |
| Meta jest, 3 named files (Task 2) | 420 passed |
| `codecheck`, `lint` (0 errors), `find-deadcode`, `check:ipc-contract`, prettier | pass |
| `lint-translations`, `i18n-churn-guard` | 0 hard failures, clean |
| Locale shortstat | 47 files, 45 insertions, 92 deletions |
| Golden recordings unchanged except `deltas.json` | yes |
| Meta jest, whole project | 4836 passed, 29 skipped, 9 failed (below) |

### Meta failures, none in a file this plan touched

- `cargoFeatures.test.ts`: the lockfile crate-name pin lacks `zcheapstr`. `src-tauri/Cargo.lock` and `meta/` are unchanged
  since the base commit, so it was already there. Not fixed.
- `downloadHelperBinaries.test.ts`: this worktree lacks the gitignored `public/bin/.release_tags`.
- `shimAbiGate.test.ts`: 7 failures in the full run; the file passes when run with only the other two failing files.

## Deviations from Plan

1. **[Rule 3]** The Windows clippy run needed a stand-in folder that `tauri.windows.conf.json` names
   (`build/bin/arm64/win32`, gitignored). The plan named only the macOS ones.
2. `src/frontend/components/UI/ActionOutcomeNotice/__tests__/ActionOutcomeNotice.test.tsx` is changed too: it calls
   `pushVerifyOutcome`, whose first argument is now the game.
3. The existing row test in `repair.rs` whose lock-held row ends `busy` now expects the busy text, as the plan's table says.

## Owed

- `graphify update .` in the main checkout.
- Live checks, after restarting the running dev instance on the merged code. Under `pnpm tauri:dev` macOS may hide the
  notification, so read `gamelib.log`: a sent one leaves a line starting `notify():`, a skipped one leaves none.
  1. Verify a game and stay on its page: in-app message, no notification.
  2. Verify, switch to another app before it ends: a notification, and the in-app message on return, same words.
  3. Verify, turn Wi-Fi off within a few seconds, stay on the page: "You're offline…" in app, no Retry, and a log line
     `Connectivity: fresh check (verify) -> offline`. Turn Wi-Fi on again right after.
  4. A real failure while online: in-app "Verify failed" and the row's text with Retry, no notification.
  5. Verify a game Mac Steam owns with Steam closed: Steam may come to the front, then a notification says Steam is
     checking. Judge whether that one is welcome.
  6. Stop a running Verify: nothing anywhere.
  7. With the store tab open and in front, a result shows in app and sends no notification.
  8. Windows and Linux, once each: checks 1 and 2.

## Known Stubs

None.

## Self-Check: PASSED

Commits `9190153ffe`, `64b7d579fb` and `0c28bb66fe` are ancestors of HEAD; the modified files are in them.

## Live results, macOS, 2026-12-31

Read from `gamelib.log` against the macOS log of which app was in front.

| Verify ended | In front | Notification | As decided |
| --- | --- | --- | --- |
| 12:34:31 | VS Code (since 12:34:27) | sent | yes |
| 12:36:52 | GameLib (since 12:35:09) | none | yes |
| 12:37:14 | GameLib | none | yes |
| 12:38:49 | VS Code (since 12:38:40) | sent | yes |

- Checks 1 and 2 passed.
- Check 3 passed at 12:42:05: the Verify failed, `Connectivity: fresh check (verify) -> offline` followed, and the app said
  "You're offline. Verify needs an internet connection." GameLib's own periodic check noticed only at 12:42:10. No
  notification was sent.
- Check 6 cannot be done: the game page has no way to stop a Verify.
