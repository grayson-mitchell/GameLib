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
Rust change is a comment. Not checked in the running app.

## Live checks owed

- Setting "Delete Steam games directly in GameLib" off: uninstall a game with the tick on, accept in Steam; its
  `GamesConfig/<appId>.json` is gone.
- The same, cancelled in Steam: the file stays.
