---
created: 2026-11-28T00:00:00.000Z
title: 'shortcuts_exist and existsAfter read a foreign same-named item as a GameLib shortcut'
area: shortcuts
severity: minor
platform: any
ready: code
found_by: 'Quick 261128-t0m, tracing a refused macOS add through the renderer: existsAfter is true because the foreign bundle is present.'
files:
  - src-tauri/crates/gamelib-shortcuts/src/exists.rs
  - src/backend/sidecar/shortcutsResolvers.ts
  - src/frontend/screens/Game/GamePage/actions/shortcutsToggle.ts
---

## Problem

`shortcut_path_present` answers presence, not ownership, for both the mount probe (`shortcuts_exist`) and `existsAfter`,
on every platform. A foreign same-named item therefore shows the shortcuts switch on, Remove refuses to delete it
(D-29), and the switch never turns off. After quick 261128-t0m a refused macOS add also answers `existsAfter: true`, so
`toggleShortcuts` reports no inline failure while the Rust notice says the shortcuts could not be created.

## What fixing it would change

Judge presence with the creation proofs in `proof.rs` that removal already uses, so a same-named item GameLib did not
write reads as absent. The `golden/exists` replay pins the TypeScript's presence semantics, so the change is a delta
that has to be recorded against it.
