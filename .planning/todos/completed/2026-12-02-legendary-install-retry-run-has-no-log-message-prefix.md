---
created: 2026-12-02T04:20:00.000Z
title: "The install's MemoryError retry runs without the `Installing <app>` log message prefix, so the second run's Running command line reads differently"
area: legendary
files:
  - src/backend/storeManagers/legendary/games.ts:643-657 (the retry's call options carry no logMessagePrefix)
  - src-tauri/crates/gamelib-legendary/src/game/install.rs (the retry's RunOptions, copied as recorded)
  - src-tauri/crates/gamelib-legendary/tests/fixtures/golden/flows/flows--install--memory-error-retries-with-max-shared-memory.json
severity: minor
platform: any
ready: code
---

## Problem

Recorded by the 91-09 flows golden (D-20 candidate 1), copied by 91-14. The first install run is called with `logMessagePrefix: 'Installing <app>'`; the retry with a higher memory limit is called without one, so its `Running command:` line starts with the default word and a reader of the per-game install log cannot tell the second run from a stray command. The retry also reuses the first run's log writer, which has already rotated.

## Solution

Not part of the port. Give the retry the same prefix (or `Retrying <app>`), and update the retry golden in the same step.

## Resolution 2026-12-10

Fixed in f3b81d5c75 (91.2-19, D-48 B): the retry's run carries the first run's `Installing <app>` log message prefix; delta key legendary-install-retry-carries-the-prefix (the replay holds a retry call to the first call's prefix; the goldens are not edited).
