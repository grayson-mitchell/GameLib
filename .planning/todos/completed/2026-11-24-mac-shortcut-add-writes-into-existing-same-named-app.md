---
created: 2026-11-24T00:00:00.000Z
title: 'Adding a macOS shortcut writes into an existing same-named .app instead of replacing or refusing it'
area: shortcuts
severity: minor
platform: macos
ready: code
found_by: 'Phase 94 plan 94-24, filing the quirks the Rust port copied for parity (D-20, D-23). The TypeScript did the same.'
files:
  - src-tauri/crates/gamelib-shortcuts/src/mac.rs
  - src-tauri/crates/gamelib-shortcuts/tests/golden_add.rs
---

## Problem

`write_mac_app` (ported from `generateMacOsApp`) resolves `~/Applications/<sanitized title>.app` and calls
`create_dir_all` on `Contents/Resources` and `Contents/MacOS`, then overwrites `Info.plist` and `run.sh`. It never
checks whether that `.app` already exists. When it does (another game whose title sanitizes to the same name, or an
app the user put there by hand) the add writes into that bundle: GameLib's `Info.plist` and `run.sh` replace the files
of the same name, and every other file in the bundle stays. The result is a bundle that is part the user's app and part
GameLib's launcher, which launches the wrong thing.

The sanitizer makes collisions easy to reach: titles that differ only in characters it strips (`:`, `?`, trademark
signs) land on one folder name. The Rust port copies this on purpose, because the golden cases pin the TypeScript's
behaviour and the removal side (D-29) only deletes what GameLib wrote.

## What fixing it would change

Refuse the add (a named error the renderer can show) when the target `.app` exists and `run.sh` is not GameLib's launch
script, and replace the bundle when it is GameLib's own. That needs the proof check the Desktop link already uses
(`mac.rs`), a new golden case and a recorded delta against the TypeScript.

## Resolution

Fixed 2026-11-28 by quick 261128-t0m (RED `14928d118`, GREEN `d002688b4`; RED `6e469b79e`, GREEN `0c35b55bf`).
`write_mac_app` in `src-tauri/crates/gamelib-shortcuts/src/mac.rs` now judges what stands at
`~/Applications/<sanitized title>.app` before it writes anything. If `is_gamelib_bundle` cannot prove GameLib wrote it
(a foreign or missing `run.sh`, a foreign `Info.plist`, a regular file, a symlink), the result is
`MacAppRefused::Unproven`: nothing is written or deleted, `add_mac` records the bundle in `AddOutcome.refused` and
`failed` (`<bundle>: not written: <bundle> is not a GameLib shortcut and was left in place`), no Desktop item is made
and one fixed-words log line is noted (no path, no title). If the proof holds, the bundle is removed with `clear_proven`
and written fresh, so no stale file survives. Both rules reuse the Desktop link's proof and clear; no new proof was
written.

The delta against the TypeScript is recorded in prose in the module docs of `mac.rs`, `add.rs` and
`tests/golden_add.rs`. There is no `deltas.json` entry: those files key a delta to a recorded case id, no recorded case
seeds an Applications bundle before an add, and 94-24 deleted the oracle that could record one. No fixture was edited.

Tests: two cases in `tests/golden_add.rs` (a foreign, run.sh-less or file-shaped bundle is refused and left byte for
byte, on the renderer and store-manager paths; a re-add over GameLib's own bundle equals the recorded
`darwin-plain-legendary-menu-only` tree with no stale `shortcut.icns` or extra file) and a writer matrix in
`mac.rs` (absent, replaced, four unproven shapes, a link never followed, the Display text).

Renderer trace: the named error reaches the store-manager rejection (`Could not write shortcuts: ...`), the outcome's
`failed` and `refused`, the `ADD_FAILED` notice and the log. `src/backend/sidecar/shortcutsResolvers.ts` collapses the
outcome to `existsAfter`, and `shortcutsToggle.ts` reads only that boolean, so no renderer mapping existed to extend and
no TS changed.

Follow-ups filed:
`.planning/todos/pending/2026-11-28-shortcut-exists-reads-a-foreign-same-named-item-as-a-gamelib-shortcut.md` and
`.planning/todos/pending/2026-11-28-linux-and-windows-shortcut-add-overwrites-a-same-named-file-gamelib-did-not-write.md`.
