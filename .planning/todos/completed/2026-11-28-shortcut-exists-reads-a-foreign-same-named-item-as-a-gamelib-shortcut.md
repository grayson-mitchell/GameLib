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

## Resolution (quick 261204-oyh, 2026-12-04)

**Change.** Removal's `Verdict` and `judge` moved, unchanged in logic, from `remove.rs` into `exists.rs` as
`pub(crate)`, and presence, `existsAfter` and removal all call them. `exists::shortcut_proven` is `judge == Ours`, and
`exists::shortcuts_proven_at` is `shortcuts_exist_at` (the title gating and path selection `golden/exists` pins) with a
predicate that judges the Desktop path with the menu path as its bundle and the menu path with none, the pairing
`remove_shortcut_files` uses. `shortcuts_proven_at` now answers `shortcuts_exist` (the mount probe), add's
`existsAfter` and remove's `existsAfter`. Remove's macOS Desktop wording (`had_desktop_item`) is `shortcut_proven` on
the Desktop path, so it names the Desktop only when GameLib's own item was there. `shortcut_path_present` and
`shortcuts_exist_at` stay `pub`, documented as the TS's bare presence test kept for the replays; no op answers from
them.

**Presence now equals what Remove can delete.** A dangling macOS Desktop link whose target is exactly the Applications
bundle path still counts (261026-ctm: Remove deletes it). A link anywhere else, a Linux or Windows link, a Heroic
`.desktop` or `heroic://` `.lnk`, a bundle without GameLib's `run.sh` and plist, a regular file or folder at a shortcut
path, and an item that cannot be read do not.

**What the user sees.** The refused macOS add (quick 261128-t0m) now answers `existsAfter: false` alongside
`ADD_FAILED`, so `toggleShortcuts` sets the switch off and shows the inline failure, matching the Rust notice. A Remove
that leaves only a same-named item GameLib did not write answers `existsAfter: false` with the success notice
(`REMOVED_MAC` / `REMOVED`), `refused` still lists the item, and the switch turns off.

**Golden record.** Arm 1 (`exists_replays_every_shortcuts_exist_golden`) is unchanged and still replays all 58 TS
answers through `shortcuts_exist_at` with the bare presence test. `golden/exists/proof-deltas.json` records the 45
cases whose TS answer was `true` and whose seeded items GameLib did not write (every recorded `true` except the two
`darwin-plain-desktop-symlink-*`), each with one `quick 261204-oyh:` reason and `exists: false`; no recorded case,
`MANIFEST.json` or `deltas.json` changed. Arm 2 replays all 58 cases through the production `shortcuts_proven_at` (58
of 58 on this host). Arm 3 writes each delta case's menu item as GameLib writes it and answers `true` (25 of 25), so
the delta is about ownership, not path selection. A gate holds the key set to the rule over the goldens' own inputs; a
delta with one key dropped turned both the gate and arm 2 red, and restoring it turned them green.

**Where the todo was not exact.** The TS files needed only doc comments and one named jest case (the refused macOS
add answers false: switch off, `setFailed(true)`), because the renderer already sets its state from the answer alone.
The fallout was in the tests: `golden_add.rs`'s `LnkRunner` wrote the one byte `L`, which `is_gamelib_lnk` does not
prove, so it now writes the `.lnk` header plus UTF-16LE `SCRIPTED-LNK <GAMELIB_LNK_ARGS>`, and the older-form rewrite
test compares each path with exactly that spawn's bytes. The three refused-add tests' "deliberately not asserted"
comments became assertions (darwin `!exists_after`; linux and win32 `exists_after` from the other file GameLib wrote,
then `shortcuts_proven_at` false once that file is deleted, the foreign item still in place). Three `tests/remove.rs`
op assertions flipped to `existsAfter: false` with the success notice, the removal replay also checks that no planned
item is `shortcut_proven` afterwards, and a new macOS test pins `REMOVED_MAC` for a foreign Desktop file beside a
GameLib bundle. Two `gamelib-shell` tests in `shortcuts_dispatch.rs` encoded bare presence: the bare `Contents` bundle
now reads false and a real add reads true, and the dangling-link test is renamed
`a_dangling_desktop_link_counts_only_when_it_targets_the_bundle_path` (to the bundle path true, to `gone.app` false).
The `exists.rs` unit tests' empty `.lnk` seeds now write the UTF-16LE launch URL.

**Residuals.**

- An unreadable GameLib item reads absent (refuse on unknown, as removal already does); Add then reports a failure
  (`WriteRefused::Failed`) rather than a refusal.
- A partial add (one file GameLib wrote, one refused) still answers `existsAfter: true` with `ADD_FAILED`, by the
  261012-ca6 / D-18 rule ("do shortcuts exist now": a removable shortcut exists). Not this todo.
- A file crafted to carry GameLib's marker and launch URL reads present, the D-22 residual removal and the writers
  already accept.
- The ubuntu CI leg owes the real-Unix-symlink run of the darwin arms.

**Tests.** `gamelib-shortcuts` on this Windows host: 267 passed, 1 ignored before; 274 passed, 1 ignored after (lib 137
to 141, `tests/remove.rs` 23 to 24, `tests/golden_paths.rs` 6 to 8, `tests/golden_add.rs` 43 to 43). `gamelib-shell
shortcuts_dispatch::`: 24 passed before and after. Symlink skips on this host: 0. Clippy with `-D warnings`,
`cargo fmt --check` and `rustfmt --check src/shortcuts_dispatch.rs` are clean. The five scoped jest suites went from 177
to 178 passing; the fixture redaction scan passes with the new delta file (8 of 8).

Commits: `2f98042cf` (the shared verdict, the proven-presence op and its wiring, the test fallout), `ee20815b4` (the
`golden/exists` proof delta, arms 2 and 3, the gate), `6ff64c719` (the TS docs and the named jest case).
