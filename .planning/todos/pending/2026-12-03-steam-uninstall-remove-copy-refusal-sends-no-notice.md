---
created: 2026-12-03T12:00:00.000Z
title: "Steam native uninstall refused by remove_copy's own guards settles the tile with no notice"
area: steam
files:
  - src-tauri/crates/gamelib-steaminstall/src/delete.rs (remove_native_install_directly)
severity: medium
platform: any
ready: code
---

## Problem

When the gamelib-safety check says yes but Rust `remove_copy` refuses with its own guard (a symlinked install root,
`install in progress`, a nested installdir past the pre-check), `removeNativeInstallDirectly` sends only
`gameStatusUpdate done` and answers `refused`. No `removalRefusedNotice` or `steamRequestNotice` is pushed, so the tile
settles and nothing tells the user why the game is still installed.

Recorded by the 90.1-08 oracle (`uninstall--gamelib-refused-symlinked-root`, `uninstall--gamelib-refused-install-in-progress`)
and copied as recorded by 90.1-13 (D-18).

## Fix

Push a notice for a `remove_copy` refusal too: either the generic removal notice with a reason mapped from the
`remove_copy` reason, or a `steamRequestNotice` kind for it. Add the catalog copy and re-record the two cases.
