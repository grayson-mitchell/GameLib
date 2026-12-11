---
created: 2026-12-02T05:10:00.000Z
title: "The move-install's guarded delete of the old folder only knows legendary's installs, not the other stores' (D-30)"
area: legendary
files:
  - src-tauri/crates/gamelib-launch/src/move_install.rs (removal_request, RemovalGuard)
  - src-tauri/crates/gamelib-legendary/src/game/move_install.rs (known_installs, the guard)
  - src-tauri/crates/gamelib-legendary/tests/fixtures/golden/move/deltas.json (move-old-folder-delete-through-safety)
  - src/backend/utils.ts:887-1035 (moveOnUnix, the `rm -rf` this replaces)
severity: medium
platform: any
ready: code
---

## Problem

D-30, the third deliberate delta of phase 91: after a good rsync the old install folder is removed through gamelib-safety (`check_removal`, then `remove_tree`) instead of the TS `rm -rf`. Only a `Yes` deletes, a symlink is unlinked and never followed, and a refusal or an `Unknown` leaves the folder with one fixed warning (`Left the old install folder in place: <reason>`).

What the request can see in phase 91 is the legendary installs (`installed_games`, third-party entries too), plus the user's home, the app folder, the destination and the folder the user chose as protected roots. The other stores' install roots (Steam, GOG, Amazon, Humble, sideloaded games) are not known to the crate yet, so a legendary install folder that holds, or sits inside, another store's game is not recognised as nested and the guard cannot refuse it. The rsync that runs first would already have moved those files into the destination, so the risk is a wrong delete of the leftover skeleton, not of the files, but the guard is weaker than the README section 2b rules ask for.

## Solution

When 92 gives the GOG and Nile managers the same mover (`gamelib-launch::move_install`), feed `RemovalGuard.known_installs` from the one list of every store's installs (`gamelib-safety`'s `Known` is the shape) instead of the legendary map alone, and add a golden case with another store's install nested in the old folder. Until then the delete is safe in the direction that matters: it removes only what is recorded as this install's folder, never follows a link, and refuses on anything it cannot read.

## Resolution 2026-12-11

Fixed in 9b33e2adaf (91.2-23, D-48 D, D-30). `legendary_move_install` takes `knownInstalls`: the router passes `collectKnownInstalls(deps, { runner: 'legendary', appName })` (every store's installs, its own key excluded, `null` when a manager could not list) and Rust joins it with its own legendary installs before the safety request. A GOG install inside the old folder therefore reaches the guard, and a `null` list is read as unknown and refuses the delete while the move still answers done. Delta key legendary-move-delete-sees-every-store; the router cases pin the list built when the move starts.
