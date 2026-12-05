---
created: 2026-11-29T12:00:00.000Z
title: "resumeInterruptedSteamInstall clears steamResumePending, pushes it, and writes no steam_library bytes"
area: steam-library
severity: medium
platform: any
ready: code
files:
  - src/backend/storeManagers/steam/library/resume.ts
  - src-tauri/crates/gamelib-steamlib/src/groups.rs
---

## Problem

The up-front clear of `resumeInterruptedSteamInstall` sets `steamResumePending: false` on the library entry and sends
`pushGameToLibrary`, but never writes `steam_library`. The store still holds `steamResumePending: true`, so a restart
before another write persists the library re-surfaces the resume the user has just acted on.

Found by golden/resume `resume--interrupted-clear-pushes-without-persist` (89-05): the renderer sees `false`, the file's
sha256 equals the seed's.

## Copied, not fixed (D-20)

`ResumeOp::ClearPending` (89-08) is `PersistClass::Skip`, so the golden replays byte for byte: the entry is pushed and the
bytes on disk are unchanged. The in-memory owner holds `false`, so the next write of any entry persists it.

## Fix

Make `ClearPending` `PersistClass::Coalesced` (one word in `ResumeOp::persist_class`). That changes the bytes of
`resume--interrupted-clear-pushes-without-persist`, so it is a deliberate golden update with a `deltas.json` entry naming
it, not a quiet fix. Decide it when Phase 90 ports `resumeInterruptedSteamInstall` onto `Owner::resume`.

## Resolution (2026-12-03)

`ResumeOp::ClearPending` is on the coalescing schedule, so the click's clear is in `steam_library.json` after the window and a window reload or a restart reads `steamResumePending: false`. Quick 261203-chy, commits 67e7b6f30 (tests) and e26851b22 (fix). The deliberate golden difference is named in the new `golden/resume/deltas.json` (`resume--interrupted-clear-pushes-without-persist`), and the replay builds its expected bytes from the recording (the recorded file with its game replaced by the recorded `entryAfter`).

What the todo had wrong: it said a restart offers the resume again that the user just acted on. For a real interrupted install that is still so after the fix, and is right: the manifest or the breadcrumb is evidence, and boot surfaces it again. What the fix changes is the file, and the reload inside one session. The todo also expected the fix to wait for Phase 90 porting `resumeInterruptedSteamInstall`; the writer was already the Rust owner's (`steamlibResume`), so no TypeScript changed.

Evidence (run on Windows, `gamelib-steamlib` only; the live app was not run). The new and changed tests failed for the planned reasons before each fix, then passed. After: the whole crate 155 passed with 0 failed, `cargo fmt --check` and `cargo +1.99.1 clippy -p gamelib-steamlib --all-targets -- -D warnings` clean, `cargo check -p gamelib-steamsvc` clean, `steamLibPortComplete.test.ts` 62 passed, and the only golden files changed are three `deltas.json` (no recorded case, no `MANIFEST.json`).
