---
created: 2026-12-13T00:00:00.000Z
title: "GOG import answers success and records nothing when the game's install info cannot be had (92-23 quirk, library.ts:1156)"
area: gog
files:
  - src-tauri/crates/gamelib-gog/src/game/import.rs (import_into_library: the `install_info` None arm answers Ok(None))
  - src/backend/storeManagers/gog/library.ts (:1155-1160, `if (!gameInfo) return`)
  - src/backend/storeManagers/gog/games.ts (:308-331, importGame goes on to addShortcuts and answers the run's result)
severity: medium
platform: any
ready: code
closed: "2026-12-13, fixed by 6f1f24dfc5 (fix(92.1-05)); delta gog-import-without-install-info-answers-an-error"
---

## Problem

Found while porting `GOGGame.importGame` in plan 92-23 (D-13). `GOGLibrary.importGame` starts with `getInstallInfo(data.appName)`
and returns when it answers nothing (offline with nothing cached, signed out, an unknown product, a failed `gogdl info`), so
the game is never written to `installed.json`. `GOGGame.importGame` does not look at that: it goes on to `addShortcuts` and
answers the `gogdl import` run's own result, which has no `error`. The user is told the import worked and the game is not in the
library as installed.

92-23 keeps it at parity (no recorded case reaches it: every import case that gets this far has an info answer) and says so in
`import.rs`.

## Proposal

Make the "no install info" arm an error the caller can read: log one fixed line (`Failed to import <app>: no install info`) and
answer `error` with the same text (the shape of the other failed arms of `import_game`), written without a path or a runtime
message. One `fix(92-NN)` commit, its key in `golden/install/deltas.json`, a case that makes `info` answer nothing (the 92-07
`info-unknown-app` transcript is one). D-13.
