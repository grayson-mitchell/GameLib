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

## Resolution (2026-12-03)

`ResumeOp::Surface` is on the coalescing schedule, so the boot surface's marker is in `steam_library.json` after the window. Quick 261203-chy, commits 551daae42 and 63bdd4725 (the rule that clears an unbacked marker), ff3681f47 (the reconcile replays now run on Windows too), 67e7b6f30 (tests) and e26851b22 (the fix).

What the todo had wrong or missed:

- It said the bytes of `resume--init-surface-scan-unavailable` change. They do not: its seed already holds the marker, so the surface changes no value. That case is not a delta and stays byte-identical.
- It missed three recorded cases whose bytes do change: `reconcile--crash-mid-install-incomplete`, `reconcile--crash-mid-update-incomplete` and `reconcile--init-sequence`. Their replay was `#[cfg(unix)]`, so a Windows run of the one-word fix would have been green and the Linux and macOS CI legs red. The replays now run on Windows (21 cases compared) and the three are named in `golden/reconcile/deltas.json` as `surface-persists-the-marker`; the init case `resume--init-surface-acf-scan-only` is named in `golden/resume/deltas.json`.
- It said nothing is lost because the marker is derived again at every boot. Boot only ever SETS the marker, and a Refresh never writes a resume key onto an entry it holds, so a stored marker with no manifest and no breadcrumb behind it survived every boot (measured at HEAD, on a not-installed entry and on an installed one whose path and version did not change). Persisting the surface would have made that the normal case: a partial install the user removed in Steam would say "Resume Install" for ever. So the boot now also clears a marker that nothing on disk backs (`ResumeOp::ClearUnbacked`, the named delta `boot-clears-an-unbacked-resume-marker`): no manifest in the scan, no breadcrumb key, no live install. A scan that could not be answered (`ReconcileFs::downloading` answers `None` for an unreadable library list) clears nothing, and a breadcrumb or a live install is never cleared by this rule. A library drive that is not mounted reads as no manifest, so its marker is cleared and set again at the first boot with the drive.

Evidence (run on Windows, `gamelib-steamlib` only; the live app was not run). The new and changed tests failed for the planned reasons before each fix, then passed. After: the whole crate 155 passed with 0 failed, `cargo fmt --check` and `cargo +1.99.1 clippy -p gamelib-steamlib --all-targets -- -D warnings` clean, `cargo check -p gamelib-steamsvc` clean, `steamLibPortComplete.test.ts` 62 passed, and the only golden files changed are three `deltas.json` (no recorded case, no `MANIFEST.json`).
