---
created: 2026-12-30
title: The finished notification of a Steam bridge game shows its app id
area: steam
severity: minor
platform: macos
ready: live-gate
files:
  - src-tauri/crates/gamelib-steambridge/src/prod.rs
  - src-tauri/crates/gamelib-steambridge/src/install/finish.rs
  - src-tauri/src/steambridge_dispatch.rs
---

## Problem

Seen live on macOS on 2026-12-30, during the checks of batch 261227-hqd: automatic updates of Mining Mechs (1603180) and
All Will Fall (2706020) gave notifications headed by a number.

Quick 261227-hqe gave the download manager's own notifications the game's name. A bridge game's "finished" notification
does not come from there. `finish.rs` sends it, with the title from `OwnerInstallLibrary::title` and the app id when that
answers none. That function reads only the metadata record, and none of the 414 records in the operator's
`steam_metadata.json` has a `title`; the names are in the library record. So every finished bridge install, update and
optional content download shows the app id.

`steambridge_dispatch.rs` calls the same function in two more places (`title` near line 606, and near line 2013, where a
missing title becomes an empty text). What the user sees there was not checked.

The operator was not asked which of the two notifications, "Update Started" or "Update Finished", showed the number. By
the code "Update Started" has the name.

## Solution

Read the library record first and then the metadata record, as the `title` near line 807 of `prod.rs` already does, in one
shared function. With neither, use the "A game" text of quick 261227-hqe and never the app id. Test with a metadata
record that has no title.

## Fixed 2026-12-30 in `3560a330e0` (quick 261230-qzt), live check passed

The title comes from the library record, then the metadata record; with neither the notification says "A game". The two
places in `steambridge_dispatch.rs` call the same function, so they are fixed too: the waiting notice had an empty title,
and the launch head's notices and dialogs had the app id.

**Live check (macOS):** install or update any bridge game and let it finish. The "finished" notification must show the
game's name. Under `pnpm tauri:dev` notifications can be hidden, because they go to Terminal.

## Closed 2026-12-30: the live check passed on macOS

The operator installed Avernum 6 (206060) over the bridge; the "finished" notification showed its name.
