---
spike: 100
idea: scripted-live-checks
name: debug-driver-display-awake
type: standard
validates: "Given a debug build with the driver on, when a script plays and stops two games through the page, then live check D6 passes or fails without a person"
verdict: VALIDATED
related: []
tags: [testing, tauri, live-checks, macos, windows]
---

# Spike 100: Can a script run a live check?

Yes, on macOS and Windows. `src-tauri/src/dev_drive.rs` lets a script run JavaScript in GameLib's page and read the answer, over Tauri's own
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

## Windows, 2027-01-01, `77e287b0a5`

The driver needed no change. The scripts did: `drive.mjs` now lists a game's processes and the display blocks on both systems.

- **D6:** `powercfg /requests` needs administrator rights. Set `GAMELIB_POWERCFG_FILE` to a file of your choice in both shells, run
  `node powercfg.mjs` and accept its one prompt within two minutes, then run `node d6.mjs 206060 206040` (Avernum 6, then 5) within 15 minutes.
  In the other order Avernum 5 crashes when Avernum 6 takes the screen (`d6-windows-1-game-crashed.jsonl`). Steam must be running.
- **A1, A2:** `node startup.mjs`, soon after a start with Steam closed. While Steam runs, GameLib asks it about no registered game, and
  `pics=ok` only says that nothing was read. The script therefore also wants the `CM logon` line.
- **A VPN can stop `pnpm tauri:dev`.** CyberGhost blocks `::1`, the only address Vite listens on, and Tauri waits for ever. Put
  `{"build":{"beforeDevCommand":"pnpm exec vite --host 127.0.0.1"}}` in a file and add `--config <file>`.
- **F9:** `node launch.mjs <folder> direct`, then `steam`, with Steam running: Avernum 6 and 5 without Steam, then Avernum 6 through it. The script
  is a `.cmd` there. The parts for F10, F12 and the crash stay Mac only. The script clears both games' scripts, arguments and Launch without Steam.
- **F1:** `node launch.mjs <folder> closed`, with Steam closed. The quit in the game is a close request to its window, 17 s after the start.
- **F7:** `node steam-card.mjs <appId> ...` opens each game's settings and starts nothing. A game of another Steam account has no page and fails.
- **F16:** `node last-played.mjs 206060`, with Steam running. It plays for 70 s, or for the number of seconds given after the app id.
- **E6:** `node uninstall.mjs running`, with Steam running. Steam starts Avernum 6, so GameLib deletes nothing itself if the refusal fails. The
  parts `refuse`, `remove` and `install` stay Mac only.
- **E5:** `node uninstall.mjs closed <appId>`, with Steam closed, **really deletes the game** and its GameLib settings. Then start Steam and run
  `node uninstall.mjs listed <appId>`. Steam's answer comes from `steam.exe +app_status <appId>`, which writes to `console_log.txt`; the registry's
  `Installed` is not reliable. Avernum 5 was removed this way, so D6 and F9 need it installed again.
- **D1:** `node quit-move.mjs quit gog <appId> <folder on another drive>` quits twice during a move, through `quit-box.ps1`: the tray's Quit and the
  window's X are real, and so are the box's buttons. Start GameLib again and run `finish gog <appId>`, then `move gog <appId> <old folder>` to put the
  game back. It needs a GOG, Epic or Amazon game of several GB: GameLib moves Steam games on macOS only. GOG's setup may ask for permission after a move.
- **D2:** `node quit-uninstall.mjs gog <appId>` REALLY DELETES that game. It quits twice during the uninstall and answers No. Windows may ask for
  permission for GOG's uninstaller. With `steam <appId>`, Steam must be closed, and it quits once; then start Steam and run `uninstall.mjs listed <appId>`. `quit-box.mjs` is the part it shares with `quit-move.mjs`.
- **D4:** `node quit-game.mjs gog <appId>` starts an installed game by a link, quits GameLib with the X and answers Yes, which ENDS THE GAME at once.
  Start GameLib again and add `after` to read what flashed in its page before the exit.
- **G6:** `node wrong-folder.mjs away|after|back <appId> ...`, in that order, with GameLib started again before `after`. It moves an installed GOG
  game's folder and uses GameLib's real folder picker. The full usage is at the top of the script.
- **B1 to B4:** `node disk-full.mjs fail <runner> <appId> T:` installs that game on a small test disk and FILLS THE DISK UP; `retry` frees it and presses Retry,
  then `node verify.mjs <runner> <appId> intact`, then `remove`. Make the disk first (an 8 GB VHDX, one permission question). GOG's setup asks for permission too.
- **C1 to C3:** `node queue.mjs remove <bigId> <smallId>` (C2, leaves nothing behind), then `resume` with the same two (C1, C3, INSTALLS both; one permission
  question each), then `uninstall <id>` for each. GOG games that are not installed.
- **C4, second half:** `node redist.mjs <gogId> <epicId>` INSTALLS both, in about 8 minutes, with one permission question near the end. The GOG game must need setup
  files that are not in GameLib's `tools/redist/gog` (Empire Earth Gold: DirectX). Then `queue.mjs uninstall` and `saves.mjs uninstall`.
- **After a store page** has been open inside GameLib, the driver gets no answer from the page any more. Start GameLib again.
- **E8 and F2 on Windows:** `node uninstall-watch.mjs watch <appId> <minutes>` and `node args-watch.mjs watch <appId> <minutes>`, while a person clicks. Windows can make any game need administrator rights: Properties > Compatibility of its exe.
- **While another session has changes under `src-tauri/`:** run a copy of the last built `gamelib-shell.exe`, kept in the same folder, next to Vite. `tauri dev` would build those changes too.
- **F13 on Windows:** `node args-watch.mjs watch <appId> <minutes>` writes down the manifest too; a person presses Play and pauses the update in Steam.
- **E13 on Windows:** `node uninstall-watch.mjs watch <appId> <minutes>`, with a very large game.
- **F8 on Windows:** `node needs-steam.mjs <appId> ...`, with Steam open or closed.
- **I11:** `node wrong-date.mjs <runner> <app id> <minutes>`, started before a person changes the date. Claude is cut off while the date is wrong.
- **I5:** `node amazon.mjs play|stop|uninstall|install <app id> <folder>`. `uninstall` really deletes the game. `early` is I12: it uninstalls while the details are read, so take the game out of `store_cache/nile_install_info.json` first, with GameLib closed.
- **I13:** `node uninstall-early.mjs install <appId>`, then `forget` with GameLib closed, then `early` after a fresh start. It deletes the game; Windows asks twice in all.
- **C10, C11:** `node resume-file.mjs uninstall|pause|quit|again <runner> <appId> [MB]`, in that order; start GameLib again after `quit`. `uninstall` really deletes the game, `pause` installs it.
- **F21:** `node asked-note.mjs <appId>`, then `args-watch.mjs watch` while a person presses Play, then `asked-note.mjs <appId> clear`.
- **C9 on Windows:** `node client-update.mjs <appId> <name> <minutes>`, while a person runs, pauses and resumes an update in Steam.
- **F11 on Windows:** `node args-watch.mjs set <appId> <arguments>` and `watch <appId> <minutes>`, while a person presses Play and answers Steam.
- **E1 to E4, E7, E10, E11:** `node uninstall-watch.mjs prepare <appId>` and `watch <appId> <minutes>`, while a person uninstalls the game.
- **A9:** `node names.mjs`, after a person has signed out of Amazon and in again, looks for the account names, ids and tokens in the logs, without printing them.
- **G1, G2:** `node declined.mjs start <gogId> <epicId>`, where a person declines Windows' question, and `again` over 8 minutes later. Uninstall the game well before, and ask for
  the No on its own.
- **G3:** `node shortcuts.mjs page <appId>`, then `add`; a person looks at the icon. **G4:** `queue.mjs uninstall`. Copy the saves first: Balrum keeps them in its folder.
- **H1:** `node verify.mjs legendary <appId> intact`, then with a file, then with a file and `away`.
- **H3:** `node verify-busy.mjs <appId to download> <appId to verify>`, both from Epic. The download is cancelled and its files are deleted.
- **G5:** `node comet.mjs <appId>` plays an installed GOG game for a few seconds and looks for the account in the logs, without printing it.
- **I1:** `node saves.mjs install|sync|uninstall <appId> [local saves folder]` only downloads, and stops when there are local saves.
- **A15:** `node signed-in.mjs [minutes]` reads only the log and the time of GOG's token renewals, for 130 minutes by default.
- **G7:** `node version.mjs pin <appId> <older version>`, a restart of GameLib, `kept`, then `unpin`. Someone must answer the permission questions.
- **H6:** `node verify-front.mjs <runner> <appId>` takes the front of the screen for about half a minute: do not type meanwhile.
- **H2:** `node verify.mjs gog <appId> <file>` changes one byte of that file and lets the page's Verify repair it; with `intact` nothing is damaged.
  Too little space: `node move.mjs <runner> <appId> T:\Games`, then `node verify-full.mjs <runner> <appId> <file> T: [MB to leave free]`, which FILLS THE DISK UP, then `move.mjs` back.
  Copy the game's folder first and compare afterwards: Verify can change more than that file.
- **H10:** the same with `nile` and two numbers, as `T: 1024 3410`: the MB to leave free for the first Verify and for the second.
- **E9:** `node uninstall.mjs unadopted <appId>`, with Steam running and the game not installed. It installs the game and **deletes it**.
- **E12:** `node uninstall.mjs closed <appId> <file in the game's folder>` first tries it with that file locked, then frees it and **deletes the game**.
  Take a file that is not among the game's newest. In GameLib, Install on the page of this game starts at once, without a box.
- **Notices beside a store page** (todo `2026-12-30-in-app-notices-are-hidden-behind-store-pages.md`): `node notices.mjs [seconds per step]` raises two
  test notices, opens each store page and prints what to look at, about a minute in all. A person watches the window. Tried against a stand-in page only.
- The driver listens before the page has loaded. An error about `window.api` right after a start means: wait some seconds.

| Record | Result |
|---|---|
| `startup-windows.jsonl` | A1 and A2 pass |
| `d6-windows-2.jsonl` | D6 pass, 47 s |
| `launch-windows-direct.jsonl`, `launch-windows-steam.jsonl` | F9 pass, 27 s and 16 s |
| `uninstall-windows-running.jsonl` | E6 pass, 14 s |
| `uninstall-windows-closed.jsonl`, `uninstall-windows-listed.jsonl` | E5 pass, 8 s and 22 s |
| `uninstall-windows-locked-1.jsonl`, `uninstall-windows-locked-2.jsonl` | E12 before the fix: the log does not name the locked file (1 did by luck), the rest pass, 15 s each |
| `uninstall-windows-locked-3-fixed.jsonl` | E12 pass, 15 s |
| `quit-move-windows-quit.jsonl`, `-finish`, `-back` | D1 before the fix: an error notification after Yes, the rest passes; 30 s, 54 s and 46 s |
| `quit-move-windows-fix-1-incomplete.jsonl`, `-finish-fixed` | D1 with a first fix that was not enough; the finish was run with the full one |
| `quit-move-windows-quit-fixed.jsonl`, `-finish-back` | D1 pass, 33 s and 43 s |
| `quit-uninstall-windows.jsonl` | D2 pass for a GOG game, 88 s |
| `quit-uninstall-windows-steam.jsonl` | D2 pass for a Steam game with Steam closed, 7 s, then Steam's own answer |
| `quit-game-windows.jsonl` | D4 pass, 18 s; its first line is the `after` of a run just before it |
| `wrong-folder-windows.jsonl` | G6 pass: 12 s, 16 s and 7 s |
| `disk-full-windows-gog-setup.jsonl` | B1 and B2 pass for a GOG game with DirectX: full disk, Retry, Verify, uninstall |
| `disk-full-windows-gog-version.jsonl` | The same for a game pinned to a version. The `retry` run ended as a fail: the permission question was not answered in time; the line after it is the finished install |
| `disk-full-windows-epic.jsonl` | B3 pass for an Epic game. The `retry` run looked too early and reads as a fail; the note and the Verify after it show the game installed and intact |
| `disk-full-windows-amazon.jsonl` | B4 pass for an Amazon game, with notes on two runs that failed by the script's mistakes |
| `uninstall-windows-amazon-early.jsonl` | An Amazon game's uninstall that failed 3 s after its page was opened |
| `queue-windows-remove.jsonl` | C2 pass: a paused download removed, its files kept and then deleted, in two runs |
| `queue-windows-resume.jsonl` | C1 and C3 pass, with Verify and the uninstalls after them |
| `verify-windows-epic.jsonl` | H1 pass: intact, damaged, damaged and the page left |
| `verify-windows-epic-busy.jsonl` | H3 pass |
| `launch-windows-other-account.jsonl` | F15 on Windows: the fail, with the keys of `loginusers.vdf`, and the pass after the fix |
| `uninstall-windows-login-screen.jsonl` | E8 pass on Windows |
| `launch-windows-administrator.jsonl` | F2 pass on Windows |
| `launch-windows-updating.jsonl` | F13 pass on Windows |
| `uninstall-windows-77gb.jsonl` | E13 pass on Windows |
| `needs-steam-windows.jsonl` | F8 pass on Windows |
| `wrong-date-windows.jsonl` | I11 pass; its script did not catch the sentence yet, the log lines at its end have it |
| `amazon-windows.jsonl` | I5 pass |
| `uninstall-windows-amazon-page-loading.jsonl` | I12: a run that proved nothing, as the details were cached, and the pass |
| `gog-presence-windows.jsonl` | A16 pass: the times of the presence reports and of the token |
| `launch-windows-asked-by-steam.jsonl` | F21 pass: the note, and Steam's question about the argument |
| `verify-windows-amazon-says-space.jsonl` | H10 pass |
| `resume-file-windows-epic.jsonl` | C10 pass: paused and quit inside a big file |
| `resume-file-windows-gog.jsonl` | C11 pass, with a first Verify that put back two files GOG's setup had changed |
| `uninstall-windows-gog-page-loading.jsonl` | I13 pass |
| `client-update-windows.jsonl` | C9 pass on Windows, but for the percent |
| `uninstall-windows-setting-off.jsonl` | E10 pass |
| `launch-windows-arguments.jsonl` | F11 pass on Windows |
| `uninstall-windows-clicked.jsonl` | E1, E2, E3, E4, E7, E11 pass |
| `verify-windows-names.jsonl` | A9 pass |
| `verify-windows-declined.jsonl` | G1 and G2 pass: declined, the box open for 11 minutes, Try again |
| `verify-windows-balrum.jsonl` | G3 and G4 pass; its `pass: false` is the folder with the saves, which stay |
| `verify-windows-amazon-full.jsonl` | H2 for an Amazon game with too little space, pass: with nothing free, then with 1 GB free |
| `verify-windows-amazon.jsonl` | H2 for an Amazon game: one damaged file, repaired |
| `verify-windows-front.jsonl` | H6 pass |
| `verify-windows-comet.jsonl` | G5 pass |
| `verify-windows-redist.jsonl` | C4, second half, pass; its `pass: false` is a name the script expected (see LIVE-CHECKS) |
| `verify-windows-saves.jsonl` | I1 pass; its `pass: false` is a check of the script that was too strict (see LIVE-CHECKS) |
| `verify-windows-signed-in.jsonl` | A15 pass; its `pass: false` is the script's first, stricter rule (see LIVE-CHECKS) |
| `verify-windows-version.jsonl` | G7 pass: pin, kept after a restart, unpin, uninstall |
| `verify-windows-gog.jsonl` | H2 fail for a GOG game with gogdl 1.3.0: one damaged file, then none, 37 s and 33 s |
| `verify-windows-gog-fixed.jsonl` | H2 pass for the same game with gogdl 1.4.1: none damaged, then one, 11 s each |
| `uninstall-windows-unadopted.jsonl` | E9 pass, 30 s |
| `launch-windows-closed.jsonl` | F1 pass, 41 s |
| `steam-card-windows.jsonl` | F7 pass, nine games, 21 s |
| `last-played-windows.jsonl` | F16 pass, 84 s |

The changed `drive.mjs`, `games.mjs`, `launch.mjs`, `uninstall.mjs` and `d6.mjs` were not run again on macOS, nor `startup.mjs` there at all.

## Learned

- Steam's `console_log.txt` tells why a start did nothing: look for `waiting for user response`.
- A shell whose text holds a game's folder name shows up in `ps` as that game, so shells are left out.

- An evaluation cannot wait for a promise. The client stores the result on `window` and asks again.
- It keeps working while a game covers the window and the page reads as hidden.
- Install in GameLib can start at once, without a dialog.
- A game GameLib has just installed needs one Play alone, because Steam has to restart to adopt it.
- A script must watch the notices, or it waits for something that GameLib has already refused.

## Not tried

Linux; boxes, file pickers and permission prompts of the system, and Steam's own windows, which are not part of the page;
notifications; a quit, after which the script has to start the app again.
