---
phase: quick-261227-d5n
plan: 01
subsystem: tests
tags: [windows, jest, steampoll, test-harness]
status: complete
commits: 4
plan_head_before: 2e680230b7b0172849709067658653405be3f68b
plan_head_after: d03262e5c23c9260ee394d5693b1c7618176153d
actuals:
  tasks: 3
  commits: 4
key-files:
  modified:
    - src/frontend/customThemes/__tests__/nordLightPalette.test.ts
    - src/frontend/screens/WebView/__tests__/storeEmbedSingleOpener.test.ts
    - src/frontend/screens/Game/GamePage/components/__tests__/labelSuiteI18nCensus.test.ts
    - meta/__tests__/sharedBridgeBottleRetired.test.ts
    - meta/__tests__/steamclientLayerNotice.test.ts
    - meta/__tests__/rendererZodGuard.test.ts
    - meta/__tests__/buildDrmNativeParts.test.ts
    - meta/__tests__/signMachOResources.test.ts
    - meta/__tests__/runTsSignals.test.ts
    - meta/__tests__/verifyRunnerBundle.test.ts
    - meta/__tests__/pruneStaleHelperBinaries.test.ts
    - src-tauri/crates/gamelib-steampoll/tests/adoption.rs
requirements-completed:
  - TODO-2026-12-25-windows-test-harness-faults-in-jest-and-steampoll
---

# Phase quick-261227-d5n Plan 01: Windows test harness faults Summary

All 11 jest suites and the steampoll adoption test now pass on win32 with test-only edits; skips are win32-gated and reasoned.

## Commits

| Task | Commit | Files |
| ---- | ------ | ----- |
| 1 | `64fbda808e` | six census suites (posix-form paths, `sep`, `basename`) |
| 2 | `a43caf7279` | buildDrmNativeParts, signMachOResources (green); runTsSignals, verifyRunnerBundle, pruneStaleHelperBinaries (win32 skips) |
| 3 | `125124e6b7` | gamelib-steampoll tests/adoption.rs (scripted HKCU reader) |
| 3 (todo) | `d03262e5c2` | todo moved to completed/ with Resolution |

## Results (win32, jest status counts)

| Suite | passed | pending | failed |
| ----- | ------ | ------- | ------ |
| nordLightPalette | 19 | 0 | 0 |
| storeEmbedSingleOpener | 3 | 0 | 0 |
| labelSuiteI18nCensus | 23 | 0 | 0 |
| sharedBridgeBottleRetired | 9 | 0 | 0 |
| steamclientLayerNotice | 27 | 8 (unchanged) | 0 |
| rendererZodGuard | 9 | 0 | 0 |
| buildDrmNativeParts | 18 | 0 | 0 |
| signMachOResources | 38 | 0 | 0 |
| runTsSignals | 2 | 6 | 0 |
| verifyRunnerBundle | 2 | 34 | 0 |
| pruneStaleHelperBinaries | 26 | 3 | 0 |

All match the plan's expected counts. Prettier clean; ESLint 0 errors (the one pre-existing restrict-template-expressions warning in verifyRunnerBundle remains, now at line 199).

Cargo: RED before the edit, `on_windows_a_changed_steam_pid_is_never_adopted` failed with left `[("480", false, Some(true))]`, right `[("480", false, None)]`. After: `cargo test -p gamelib-steampoll --test adoption` gives `55 passed; 0 failed`. `cargo fmt --check` clean. Registry probe: ActiveUser is non-zero on this box, so the green run did have a signed-in Steam to ignore (value not recorded).

## Deviations from Plan

None in behaviour. Two notes:

- **Environment:** the fresh worktree had no node_modules; ran `pnpm install --frozen-lockfile --ignore-scripts` (lockfile only, no new package; scripts skipped so husky hooks did not run).
- **Prettier reflow:** runTsSignals, verifyRunnerBundle and pruneStaleHelperBinaries show large line diffs (313/534/126 lines) because prettier does not recognise the `posixSignals` / `describeOnPosix` / `itWithExecBits` aliases as test calls and re-wraps the call arguments. `git diff -w` shows only 53/30/24 lines changed; no assertion, timeout or title changed.

## Known Stubs

None.

## Self-Check: PASSED
