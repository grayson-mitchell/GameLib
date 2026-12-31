---
spike: 100
idea: scripted-live-checks
name: debug-driver-display-awake
type: standard
validates: "Given a debug build with the driver on, when a script plays and stops two games through the page, then live check D6 passes or fails without a person"
verdict: VALIDATED
related: []
tags: [testing, tauri, live-checks, macos]
---

# Spike 100: Can a script run a live check?

Yes, on macOS. `src-tauri/src/dev_drive.rs` lets a script run JavaScript in GameLib's page and read the answer, over Tauri's own
`eval_with_callback`. It is compiled into debug builds only, is off unless `GAMELIB_DRIVE_PORT` and `GAMELIB_DRIVE_TOKEN` are set, listens on
127.0.0.1, and gives no answer without the token (tried with a wrong one).

## Run it

Set both variables (the token has at least 16 characters) in two shells. In the first, `pnpm tauri:dev --no-watch`; without `--no-watch` an edit
by another session restarts the app in the middle. In the second, `node d6.mjs 48000 40700`.

## Results, 2026-12-31, `cc1d900736` plus the driver

| Run | Games | Result |
|---|---|---|
| `run-1.jsonl` | LIMBO, Machinarium | Failed on setup: GameLib refused to restart Steam for the new Machinarium while LIMBO ran. The script did not see the notice and waited 90 s |
| `run-2.jsonl` | LIMBO, Machinarium | Pass, 26 s |
| `run-3.jsonl` | Machinarium, LIMBO | Pass, 27 s |

The block count comes from `pmset`: 0, 1, 1, 1, 0. Since run 2 each count also requires that exactly the expected games are alive.
The script also installed Machinarium (13 s) and took it through its first Play, for which GameLib restarted Steam.

## More checks, 2027-01-01

`games.mjs` holds the shared steps. `node launch.mjs <folder> direct|bridge|steam|crash` runs F9, F10 and F12, each part under a minute;
`node uninstall.mjs refuse`, then `remove`, runs E16, and `install` puts LIMBO back. `refuse` fails until the todo about the Play button is fixed. The results are in `.planning/LIVE-CHECKS.md`. `uninstall-refuse.jsonl` is from before the parts were split. Both `uninstall-*-steam-ignored-launch.jsonl` runs stopped before
uninstalling anything: Steam was waiting for an answer about Machinarium's arguments and ignored its next starts.

## Learned

- Steam's `console_log.txt` tells why a start did nothing: look for `waiting for user response`.
- A shell whose text holds a game's folder name shows up in `ps` as that game, so shells are left out.

- An evaluation cannot wait for a promise. The client stores the result on `window` and asks again.
- It keeps working while a game covers the window and the page reads as hidden.
- Install in GameLib can start at once, without a dialog.
- A game GameLib has just installed needs one Play alone, because Steam has to restart to adopt it.
- A script must watch the notices, or it waits for something that GameLib has already refused.

## Not tried

Windows and Linux; boxes, file pickers and permission prompts of the system, and Steam's own windows, which are not part of the page;
notifications; a quit, after which the script has to start the app again.
