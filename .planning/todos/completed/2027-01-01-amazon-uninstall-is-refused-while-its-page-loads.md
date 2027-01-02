---
created: 2027-01-01
title: "Amazon: an uninstall right after opening the game's page fails"
area: amazon
severity: medium
platform: any
ready: code
files:
  - src-tauri/crates/gamelib-nile/src/command.rs
  - src-tauri/crates/gamelib-nile/src/game/uninstall.rs
  - src-tauri/crates/gamelib-app/src/uninstall.rs
---

## Problem

Seen once on Windows, 2027-01-01, with Squirrel with a Gun installed (live check B4,
`.planning/spikes/100-debug-driver-display-awake/uninstall-windows-amazon-early.jsonl`): Uninstall, confirmed about 3 s after the game's
page was opened, failed with "uninstall: the store uninstall did not answer". nile's uninstall was never started and nothing was deleted.
The same uninstall 15 s after opening the page worked.

Most likely cause, read from the code and not proven: the page runs `nile install --info --json <app>`, and `NileCommand::abort_id` gives that
read the bare app name, as it does for the runs that change the game. While the read is registered, `claim_abort_id` in
`uninstall` answers `None`, which becomes `nile_uninstall:already-running`. Install, update, repair, import and move claim the same id, so
they may be refused in the same way.

`run_store` in `gamelib-app/src/uninstall.rs` drops the error text, so the log does not say why.

## Solution

- Log the fixed error text in `run_store`, and prove the cause with it.
- Give the details read an id of its own, or let the uninstall wait for it or end it. `claim_abort_id` must go on refusing a real second op.
- A test: an uninstall that starts while the details are read is run and not refused.

## Done 2027-01-02 (`5e1b36f4e5`)

Quick 270102-hxn: the details read has an id of its own, and the log names the reason. Live check I12 in `LIVE-CHECKS.md` is owed.
