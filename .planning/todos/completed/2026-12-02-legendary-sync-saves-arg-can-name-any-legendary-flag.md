---
created: 2026-12-02T04:40:00.000Z
title: "The sync-saves `arg` becomes a legendary parameter verbatim, so the renderer's 64-character string can name any flag legendary has, not just the five sync options"
area: legendary
files:
  - src/backend/storeManagers/legendary/games.ts:927-961 (`[arg]: true` in the command object)
  - src/common/types/ipc/runnerMisc.ts:56-62 (`arg` is any string up to 64 characters)
  - src-tauri/crates/gamelib-legendary/src/game/sync_saves.rs (params, copied as recorded)
  - src-tauri/crates/gamelib-legendary/tests/fixtures/golden/flows/flows--syncsaves--an-arg-can-name-the-save-path-option.json
severity: minor
platform: any
ready: code
status: "RESOLVED 2026-12-08 by 91.1-16: the renderer channel's `syncSaves.arg` is a closed enum of the four directions the renderer sends, and the Rust legendary_sync_saves op accepts only legendary's five sync options and refuses anything else as `<op>:bad-args`. Named delta: `legendary-sync-saves-arg-can-name-any-legendary-flag` in golden/flows/deltas.json."
resolves_phase: "91.1"
---

## Problem

Recorded by the 91-09 flows golden (D-20 candidate), copied by 91-15 (T-91-35, accepted for parity). `syncSaves(arg, path)` puts `arg` into the command object as a key set to `true`, so any word that starts with `-` becomes a legendary option placed right after the app name: `--force-download`, `--skip-upload` and the other sync options are the intended ones, but `--save-path` replaces the path option's place, `-y` is merged with the always-present `-y`, and a word with a space is one argument that legendary will not recognise. A word without a dash is silently dropped, so the sync then runs with no direction at all. The argv is a vector and only `sync-saves` options are reachable, so nothing is injected into a shell, but the renderer's schema says only `max(64)`. Rust adds one refusal the TS did not have: an `arg` of `subcommand` or `appName` (which would replace the command's own keys) is `<op>:bad-args`.

## Solution

Not part of the port. Bound `arg` to the five sync flags (`--skip-upload`, `--skip-download`, `--force-upload`, `--force-download`, `--accept-path`) or an enum on the renderer channel, refuse anything else, and update the arg goldens in the same step.
