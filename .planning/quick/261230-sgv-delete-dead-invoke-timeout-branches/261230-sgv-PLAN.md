---
quick_id: 261230-sgv
title: Delete the renderer's dead invoke-timeout branches
type: quick
todo: 2026-12-27-nothing-times-out-a-renderer-invoke-any-more.md
---

## Objective

No renderer invoke times out any more, so `isInvokeTimeout` is never true. The user decided (2026-12-30) to delete it and
everything only it reaches, and not to bound invokes again in Rust. Every rejection is then a failure (D-18).

## Tasks

1. `rowAction.ts`: delete `isInvokeTimeout`, the `stillRunning` option with its hand-off log, and the `release` event.
2. Its callers: `useInstallLocationActions.ts` (and `isStatusMoving`), `InterruptedMoves.tsx`, `shortcutsToggle.ts`,
   `useSteamShortcut.ts`, `RunsForMeToggle.tsx`. Delete the re-read helpers.
3. Delete the tests of those branches.
4. Close the todo.

## Verify

- jest over the GamePage tests, `tsc`, eslint and `npx prettier --check` over the files written
