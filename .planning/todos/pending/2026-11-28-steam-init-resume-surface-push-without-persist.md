---
created: 2026-11-29T12:00:00.000Z
title: "The boot resume surface marks steamResumePending, pushes it, and writes no steam_library bytes"
area: steam-library
severity: minor
platform: any
ready: code
files:
  - src/backend/storeManagers/steam/library/index.ts
  - src-tauri/crates/gamelib-steamlib/src/groups.rs
  - src-tauri/crates/gamelib-steamlib/src/reconcile.rs
---

## Problem

`SteamLibraryManager.init()` surfaces an interrupted install by setting `install.steamResumePending: true` on the library
entry and sending `pushGameToLibrary`, but it never writes `steam_library`. The persisted store keeps whatever it held
(usually no marker), so a window reload that reads the store before the next boot scan sees an entry that is not marked
resumable, although the renderer was told it is. The marker is re-derived at every boot from the manifest scan and the
install-start breadcrumb, so nothing is lost across a restart; the gap is the reload inside one session.

Found by golden/resume `resume--init-surface*` (89-05): the pushed entry carries `steamResumePending: true`, the file's
sha256 equals the seed's. The same cases record a second oddity the owner no longer has: `init()` pushes every stored game
when it loads the cache, then pushes each surfaced game again.

## Copied, not fixed (D-20)

`ResumeOp::Surface` (89-09) is `PersistClass::Skip`, so `resume_surface` replays the goldens byte for byte: the entry is
pushed, the bytes on disk are unchanged. The double push is gone by design (delta `boot-pushes-no-cache-load` in
`golden/reconcile/deltas.json`).

## Fix

Make `Surface` `PersistClass::Coalesced` (one word in `ResumeOp::persist_class`). That changes the bytes of
`resume--init-surface-acf-scan-only` and `resume--init-surface-scan-unavailable`, so it is a deliberate golden update with a
`deltas.json` entry naming it, not a quiet fix.
