---
created: 2026-12-17T05:30:00.000Z
title: "Phase 93 owes the Rust download queue its live checks, at the Phase 98 gate"
area: downloads
files:
  - src-tauri/crates/gamelib-downloads/src/actor.rs
  - src-tauri/crates/gamelib-downloads/src/watchdog.rs
  - src-tauri/src/downloads_dispatch.rs
  - src-tauri/src/downloads_runners.rs
  - src-tauri/src/downloads_steam.rs
  - src-tauri/src/downloads_handoff.rs
  - src/backend/storeManagers/steam/downloadHandOff.ts
severity: medium
platform: macos
ready: live-gate
---

## Why

Phase 93 moved the download manager into Rust and closed on goldens, regression tests and three-OS CI, with no signed
build and no operator gate (93-CONTEXT D-08). No live app run was made against the Rust queue. D-09 hands the live
checks below to the Phase 98 shell-cutover gate. None has been run.

Dev runs use `pnpm tauri:dev`. If a step needs the network off, turn it off only for that action and turn it back on
before reporting (the operator needs the network to talk to Claude). Record each check as pass or issue, with the date.

## The four D-09 checks

1. **A paused download stays paused across a restart** (D-01, D-02).
   - Do: start a GOG or Epic download, wait for real progress, press Pause, note the percent. Quit GameLib, reopen it.
   - Passes: the download is still paused and does not start by itself, also after waiting a minute. Resume continues
     from about the noted percent, not from 0%.
2. **Quitting mid-download resumes on the next start.**
   - Do: start a GOG or Epic download, wait for real progress, note the percent, quit GameLib without pausing. Reopen
     it. Then repeat the quit and reopen with a native Steam install at the head of the queue.
   - Passes: the GOG or Epic download restarts by itself within about 5 s and does not restart from 0%. It is in the
     queue, not in the finished list. The Steam head is still in the queue and shows as resumable.
3. **A live stall trip fails the download after 8 minutes** (D-05..D-07).
   - Do: queue a GOG download with a second item behind it. Once the first is progressing, find the gogdl child
     (`pgrep -fl gogdl`) and freeze it with `kill -STOP <pid>`. Leave the network on, so the offline auto-pause does
     not fire. Wait.
   - Passes: about 8 minutes after the last progress the item shows the stall error
     (`gamelib:box.error.install.stalled`), `gamelib.log` has `install stalled — no progress observed for`, and the
     next item starts. If a stopped gogdl is still listed afterwards, record that as an issue and end it with
     `kill -KILL <pid>`.
4. **The finished list survives an upgrade** (D-13). Moved to Phase 99 (98 D-12): it needs two signed builds, which the
   98 gate does not have. See `2026-12-17-phase-99-finished-list-survives-an-upgrade.md`.

## Also owed live (carried from 93-14 and 93-17)

5. **A bridge auto-update that finishes while the game is being played must not close the game** (93-14: the hand-off
   sends the router's stop only after a cancelled run, an install-mode run, or a failed router or settle run).
   - Do: have a bridged Steam game with an update pending, play it, and let the auto-update run to completion while the
     game is open.
   - Passes: the update lands in the finished list and the game keeps running.
6. **The basic flows against the Rust queue** (93-17: no live app run had been made).
   - Do: install one game to completion; pause and resume it once mid-download; quit mid-download and relaunch; let one
     auto-update run.
   - Passes: each behaves as it did before the port, the queue screen's progress moves, and the auto-update's element is
     accepted and finishes.
   - Known, not a failure: the queue's notification catalogue is loaded once at boot, so after a language change the
     queue's notifications keep the old language until GameLib is relaunched.

## Code Phase 98 also inherits (not live checks)

- Delete the bridge hand-off together with the bridge drivers: `src-tauri/src/downloads_handoff.rs`,
  `src/backend/storeManagers/steam/downloadHandOff.ts`, both hand-off frames, the `downloads_run_settled` op, the two
  hooks in `src-tauri/src/sidecar.rs` and the `BridgeHandOff` port (93-14).
- The queue's 32-bit Windows-reinstall offer goes through the existing `gogMacArchVerdict` frame and its sidecar
  listener. Whatever replaces that listener must keep serving the queue (93-15).

## Also check (added after 93-19)

- Bridge update-before-play: launch a bridged game that has a pending update. Expect the native dialog, the notice if the update is aborted, and "Update now" running the queued update to completion. Not run live by 93-19.

Also retire in Phase 98, on both sides and from the SHIMLESS_CHANNELS lists (no TS sender after 93-22): steaminstall_update_prompt_plan, steaminstall_update_prompt_answer, steamlaunch_route, gog_redist_queue_element, steaminstall_delete_cancelled, steaminstall_queue_head_installed, knownfix_fetch_remote, gog_install, gog_update, gog_apply_mac_arch, legendary_install, legendary_update, nile_install, nile_update.

## Left open by the code-review fixes (93-REVIEW-FIX.md)

- WR-02 stops the repeated abort only. A wedged run can still hold its store's abort-id claim, so retrying the same game after a stall may be refused as already running.
- WR-05 covers queue removal only. The run-generation table and the abort registry are still keyed by app name, so two stores' games with the same app name can still interfere.
- Live-check the cancel dialog: "Delete Files" removes only the cancelled install, and a cancelled update offers no "Delete Files" (CR-02, CR-03).

## Owners after the 98 split

Updated by 98-13 (2026-12-18).

- **98.3:** the bridge hand-off deletion (`src-tauri/src/downloads_handoff.rs`, `src/backend/storeManagers/steam/downloadHandOff.ts`, both
  hand-off frames, the `downloads_run_settled` op, the two hooks in `src-tauri/src/sidecar.rs` and the `BridgeHandOff` port) and the
  fourteen channels "Also retire in Phase 98" names: `steaminstall_update_prompt_plan`, `steaminstall_update_prompt_answer`,
  `steamlaunch_route`, `gog_redist_queue_element`, `steaminstall_delete_cancelled`, `steaminstall_queue_head_installed`,
  `knownfix_fetch_remote`, `gog_install`, `gog_update`, `gog_apply_mac_arch`, `legendary_install`, `legendary_update`, `nile_install`,
  `nile_update`. They have no TypeScript sender now and sit in `ORPHANS_OWNED_LATER` (`rustInvokeOrphanCensus.test.ts`) with owner
  98.3, with six more `steaminstall_*` channels the native install path left without a sender.
- **98.5's gate:** checks 1, 2, 3 and 5 and 6, and the "Also check" items (bridge update-before-play, the cancel dialog), run at the
  live gate in 98.5.
- **Phase 99:** check 4 (the finished list survives an upgrade) went to `2026-12-17-phase-99-finished-list-survives-an-upgrade.md` in
  98-02 (D-12).

## Closed 2026-12-21 (Phase 98.3, plan 98.3-16): re-homed

The live checks above (checks 1, 2, 3, 5 and 6, the "Also check" items and the cancel dialog) are items 1 to 3 of
`.planning/phases/98.3-shell-cutover-bridge-install-and-maintenance-orchestrator/98.3-UAT.md`, awaiting the Phase 98.5 live
gate. Check 4 stays with `2026-12-17-phase-99-finished-list-survives-an-upgrade.md`. The code the todo lists for 98 is done:
the bridge hand-off, both frames, the `downloads_run_settled` op and the fourteen orphaned channels are deleted
(98.3-07, 98.3-15), and the queue's 32-bit offer is the shell's (98.3-11, 98.3-12).

