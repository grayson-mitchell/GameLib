---
phase: quick-261231-g7a
plan: 01
subsystem: steam uninstall
tags: [steam, uninstall, settings]
requires: [261230-tdo]
provides:
  - "GameLib's uninstall box, with the settings tick, before Steam's own uninstall window"
affects: [the game page's danger zone, the library card's menu]
requirements: [QUICK-261231-g7a]
completed: 2026-12-31
status: complete
---

# Quick 261231-g7a: Offer to erase a game's settings before Steam's own uninstall window Summary

Worked inline from the todo, without a separate PLAN. Code: ef69d11064. The box first, then Steam, was decided 2026-12-30.

## What changed

- Uninstall opens UninstallModal for every game, from the game page and the library card. The two shortcuts that went straight to
  Steam (D-05), and the helpers that chose them, are gone.
- When Steam does the uninstall, the box adds: "Steam asks you to confirm next. If you cancel there, nothing is erased."
  English only, recorded in the baseline.
- "Erase settings and remove log" is ticked by default, as in every other uninstall. The backend (fbd4a1fe7e) erases only once the
  game is gone.
- A box that said Steam asks next sends `confirmed: false`. If Steam closes meanwhile on Windows or Linux, GameLib still hands
  over to Steam and does not delete the files itself.

## Tests

The Game, Library and UninstallModal jest suites, codecheck, eslint, prettier, cargo fmt and the translation check pass. The one
Rust change is a comment.

## Live checks, macOS, 2026-12-31

- Passed: LIMBO (48000), tick on, handed to Steam at 12:46:53 and removed: `GamesConfig/48000.json` is gone.
- Passed: Avadon: The Black Fortress (112100), tick on, handed to Steam at 12:49:35 and not uninstalled: after the two-minute wait
  the game and `GamesConfig/112100.json` are still there.
- After a cancel GameLib says "Uninstalling" for about two minutes, then "Steam didn't start the uninstall". Known and kept
  (261228-ue7, check 3). The notice was reworded afterwards, because a cancel is not a failure: "Steam didn't uninstall <game>. If
  you cancelled, nothing was changed. Otherwise, make sure Steam is signed in, then try again."
- Not checked: Windows and Linux.
