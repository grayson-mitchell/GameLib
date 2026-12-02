---
created: 2026-12-02T04:40:00.000Z
title: "An import that failed still adds the game's shortcuts, and an import that worked answers `error: ""` instead of no error"
area: legendary
files:
  - src/backend/storeManagers/legendary/games.ts:876-921 (addShortcuts before the error check; res.error = (res.error ?? '') + errorMatch)
  - src-tauri/crates/gamelib-legendary/src/game/import.rs (import_game, copied as recorded)
  - src-tauri/crates/gamelib-legendary/tests/fixtures/golden/flows/flows--import--runner-error-exit.json
severity: minor
platform: any
ready: code
---

## Problem

Recorded by the 91-09 flows golden, copied by 91-15. `importGame` starts `addShortcuts()` right after the run, before it reads the result, so a missing folder or a legendary error still puts a desktop shortcut for a game that is not installed. It then sets `res.error = (res.error ?? '') + errorMatch`, so a clean import answers `error: ''` (the key present, an empty text) and any caller that tests `'error' in res` reads success as failure; callers that test truthiness are fine, which is why it has not shown. The `ERROR:` lines are joined with no separator, so two errors run together (`[cli] ERROR: a[cli] ERROR: b`). The shortcut step stays in the TS caller in 91 (`import-post-steps-run-in-ts`), so the first half of this is a TS fix until 91.1 moves it.

## Solution

Not part of the port. Add the shortcuts only for an import without an error, set `error` only when there is one, and join the lines with a newline; update the import goldens in the same step.
