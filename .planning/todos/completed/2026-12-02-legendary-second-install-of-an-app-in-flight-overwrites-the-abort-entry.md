---
created: 2026-12-02T04:20:00.000Z
title: "A second install of an app whose install is in flight registers over the first run's abort entry, so one cancel ends only the later run"
area: legendary
files:
  - src/backend/storeManagers/legendary/games.ts:582-707 (every run uses abortId: appName)
  - src-tauri/crates/gamelib-launch/src/runner/call_runner.rs (the abort table is keyed by abort id)
  - src-tauri/crates/gamelib-legendary/tests/flows_stub.rs (install_twice_not_joined)
severity: minor
platform: any
ready: code
---

## Problem

Pitfall 6 of the 91 research, pinned by 91-14's `install_twice_not_joined`. Install and update observe their run, so the runner never joins an identical in-flight call, and both runs carry the app name as the abort id. The abort table keeps one token per id: the second registration replaces the first, so a cancel ends the later run and the first keeps downloading until the process ends, with nothing left that can name it. The queue does not start two installs of one title today, so this needs a second caller (a retry racing a slow cancel) to show.

## Solution

Not part of the port. Refuse an install or update of an app that has a run in flight (answer `abort` or an error), or make the abort table hold every token of an id and end them all. Decide in the runner, since uninstall, repair and import share the abort id.

## Resolution 2026-12-11

Fixed in 054f500e33 (91.2-30, D-48 B): install and update claim the app's abort id atomically under the abort table's lock before their first run and hold it to the end of the op (the retry run included), and answer `legendary_install:already-running` / `legendary_update:already-running` when it is held; installs of different apps still run at once. Delta key legendary-install-refuses-an-app-in-flight; `flows_stub.rs` holds the refusal, the two-app case and the released claim.
