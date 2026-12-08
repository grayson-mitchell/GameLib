---
created: 2026-12-02T04:40:00.000Z
title: "A failed force-uninstall logs "Error reading installed.json" for any rejection of the run, and a legendary run that exited non-zero still refreshes the library as though it worked"
area: legendary
files:
  - src/backend/storeManagers/legendary/games.ts:1196-1221 (the try/catch around runRunnerCommand)
  - src-tauri/crates/gamelib-legendary/src/game/uninstall.rs (force_uninstall, copied as recorded)
  - src-tauri/crates/gamelib-legendary/tests/fixtures/golden/flows/flows--forceuninstall--a-failing-run-is-logged-and-sends-no-refresh.json
severity: minor
platform: any
ready: code
status: "RESOLVED 2026-12-08 by 91.1-16: force_uninstall reads the run's result, logs `Failed to remove <app> from installed.json: <error>` for a failed run and sends the refresh only for a run that worked; the start failure keeps its own line. Named delta: `legendary-force-uninstall-logs-a-runner-failure-as-an-installed-json-read-error` in golden/flows/deltas.json."
resolves_phase: "91.1"
---

## Problem

Recorded by the 91-09 flows golden, copied by 91-15. The `catch` names `installed.json` in its message whatever failed, so a runner that could not be waited on, or (in Rust) a binary that could not be resolved, is logged as a file read error. And the result is never read: `legendary uninstall --keep-files` that exits non-zero (or is aborted) still sends `refreshLibrary`, so the renderer reloads a library that did not change. The `--keep-files` run is also the one that edits `installed.json`, so the message is not always wrong, but it is wrong for the cases it is for.

## Solution

Not part of the port. Read the run's result, log `Failed to remove <app> from installed.json: <error>` for a failed one, send the refresh only for a run that worked, and keep the start failure's own line. Update the two force-uninstall goldens in the same step.
