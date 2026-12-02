---
created: 2026-12-02T04:40:00.000Z
title: "EGL sync answers `Error` whenever stderr contains the word `error` in any case, even for a sync that worked, and creates the Windows manifests folder to unlink"
area: legendary
files:
  - src/backend/storeManagers/legendary/library.ts:873-919 (toggleGamesSync)
  - src-tauri/crates/gamelib-legendary/src/game/egl_sync.rs (egl_sync, copied as recorded)
  - src-tauri/crates/gamelib-legendary/tests/fixtures/golden/flows/flows--togglegamessync--stderr-with-lowercase-error-is-an-error.json
  - src-tauri/crates/gamelib-legendary/tests/fixtures/golden/flows/flows--togglegamessync--windows-unlink-still-creates-the-manifests-folder.json
severity: minor
platform: any
ready: code
---

## Problem

Recorded by the 91-09 flows golden, copied by 91-15. After a run that exited 0, `toggleGamesSync` still answers `Error` when stderr contains `ERROR` or `error` anywhere, so a legendary line that merely mentions the word (a game or path called `Terror`, a warning about a retried error) turns a successful sync into a failure and logs the whole stderr as an error. It also creates `C:\ProgramData\Epic\EpicGamesLauncher\Data\Manifests` on Windows before every call, including `unlink`, which has no use for it, and that needs rights some users lack (the `mkdirSync` rejection is then the only message).

## Solution

Not part of the port. Read the exit status (the run's own `error`) and legendary's `[cli] ERROR:` prefix instead of a substring, create the folder only for the enable action, and update the egl-sync goldens in the same step.
