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
