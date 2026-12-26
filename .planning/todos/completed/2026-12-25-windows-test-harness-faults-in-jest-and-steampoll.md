---
created: 2026-12-25
title: Windows test harness faults - path separators in seven jest suites and a steampoll test that reads the real Steam sign-in
area: tests
severity: minor
platform: windows
ready: code
files:
  - src-tauri/crates/gamelib-steampoll/tests/adoption.rs
---

## Problem

99-20 Sitting W, item 52, main at the v0.16.0 sources.

`pnpm test:ci`: 645 of 656 suites pass. Seven fail only because they compare `/` paths with Windows `\` paths:
nordLightPalette, steamclientLayerNotice, sharedBridgeBottleRetired, rendererZodGuard, labelSuiteI18nCensus,
storeEmbedSingleOpener, pruneStaleHelperBinaries. Four need macOS or native tools: runTsSignals, signMachOResources,
verifyRunnerBundle, buildDrmNativeParts (these should skip with a reason on Windows rather than fail).

`cargo test --workspace` (target on D:, C: was full): 10,488 passed, 1 failed, every time:
`gamelib-steampoll` `tests/adoption.rs:1619` `on_windows_a_changed_steam_pid_is_never_adopted`, left
`[("480", false, Some(true))]`, right `[("480", false, None)]`. Steam was running and signed in on that machine, so the test
most likely reads the real sign-in rather than only its scripted rig.

## Fix

posix-normalise the paths in those suites (as Phase 82 did for 13 others, see the windows-local-jest-failures memory); skip the
four tool-bound ones on win32 with a reason; give the steampoll rig its own sign-in reading. CI runs ubuntu only, so none of
this is seen there.

## Resolution (2026-12-27)

All faults were in the tests, not Windows defects (quick 261227-d5n, `64fbda808e`, `a43caf7279` and `125124e6b7`). The six census
suites (nordLightPalette, storeEmbedSingleOpener, labelSuiteI18nCensus, sharedBridgeBottleRetired, steamclientLayerNotice,
rendererZodGuard) now compare paths in posix form, or build their prefix checks on the host separator. buildDrmNativeParts and
signMachOResources were path-shape faults too, not tool-bound, and pass on win32 unskipped. pruneStaleHelperBinaries was an exec-bit
fault, not a separator one: its three darwin-fixture tests (T10, T18, T19) skip on win32. runTsSignals (6 tests) and verifyRunnerBundle
(5 describes) skip on win32, each alias stating its reason. The steampoll adoption rig now reads a scripted `ActiveUser`, so no
test in `tests/adoption.rs` reads the operator's real Steam sign-in.
