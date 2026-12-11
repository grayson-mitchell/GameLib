---
status: complete
phase: 91-epic-legendary-runner
source: [91-CONTEXT.md D-02 D-04 D-06 D-07 D-08 D-19 D-21 D-29 D-32]
authored_by: 91-01
run_by: the last plan of 91.2
started: 2026-12-11
updated: 2026-12-11
---

This is the live macOS gate contract for STO-01. STO-01 asks that Epic sign-in and sign-out, the library, install, update,
repair, move, import and uninstall, launch, and the EOS overlay run from Rust over the bundled `legendary` binary, with the
legendary TypeScript deleted, and with no new Keychain prompt and no loss of the user's Epic sign-in, library, installed games
or per-game settings. It was authored by plan 91-01 before any Phase 91 code plan runs and is run by the last plan of Phase
91.2, never by its author (live-gate-contract-authoring standing rule D-E). The phase was split (D-21): Phase 91 builds the
crate, the parsers, the flows, the EOS ops and the download-manager shims, Phase 91.1 cut over sign-in and sign-out, the
launch hooks, the native channels and the mirror, and Phase 91.2 cut the stub over, deleted the legendary TypeScript, built
the signed build and runs the gate (D-40), so the gate is scored at the end of 91.2. No item had a result when plan 91.2-26
made its one D-40 edit of this file (frontmatter, header, builds, named inputs, and every row below). Every row that was
CONDITIONAL at authoring was resolved by plan 91.2-31 against the code at `1a9c98e22e`, the head the signed v0.15.4 build
carries (`9860aa25c0` is `1a9c98e22e` plus one version-bump commit that touches no file under `src`, `src-tauri/src` or
`src-tauri/crates`), and the resolution is recorded in `91.2-VALIDATION.md` "## Contract re-check (91.2 build head)". Phase 91
depends on Phase 88.3 only and needs nothing from Lane A, the Steam phases (D-29). The gate is macOS only: Windows and Linux
are covered by golden replay, and their live check rides with Phase 99 (D-19).

The gate touches the operator's real Epic account, two or three installed titles, one small free title that it installs and
removes, the Epic login window and the EOS overlay. Nothing below edits any of them without a copy first (P3) and a restore
step after the item that changed them. The operator names every title under `## Named inputs`; Claude never picks a title to
install, move, update or uninstall. Items 5 and 6 are owed operator steps the overnight run could not do (D-32a).

## Builds under test

- **Base build (the install-over source, D-37):** the newest signed and notarized build installed at `/Applications/GameLib.app`
  at gate time, with Epic signed in on it before the upgrade (the run order starts there). At planning and at this edit it is
  **v0.15.3** (CFBundleShortVersionString `0.15.3`, TeamIdentifier `S7U223QWXJ`, CDHash `c23abdf2ef471da4e497df899db8e77ed49498fe`),
  the newest signed draft before the 91.2 build (`gh release list`: v0.15.4, then v0.15.3). It replaces the contract's earlier
  "signed 88.3 build" (91.1-RESEARCH Pitfall 6). The gate records the version actually installed in `notes.log` before the install.
- **Phase 91.2 build (every item):** the signed and notarized **v0.15.4** draft, built from `release/v0.15.4` head
  `9860aa25c062e6e5c5b9765f97000f8226178739` (`9860aa25c0`, the CI-proven `1a9c98e22e` plus one bump commit), recorded by plan
  91.2-25 in `.planning/phases/91-epic-legendary-runner/91-VALIDATION.md` under "## Signed builds (91.2)". Expected after the
  install: CFBundleShortVersionString `0.15.4`, CDHash `9c39550ee6ca814b239f5777c4c98bff75afec3d`. Check it with
  `codesign -dv --verbose=4 /Applications/GameLib.app` and `spctl -a -vv /Applications/GameLib.app` after the install.
- **D-39 rebuild, the build items 1 to 4 were last run on:** v0.15.4 failed item 1 at launch 1 (no Epic titles), and plan
  91.2-32 fixed the four causes in Rust and the schema (`8e72dc74a3`, `4d378abff4`, `2bb4a5a084`). The second pre-approved
  dispatch built the signed and notarized **v0.15.5** draft from `release/v0.15.5` head `0f670e6eb3` (main `db0b192fdf` plus
  one bump commit), run 48733713075, success on all three legs; dmg sha256 `936a10d7fe3c…`, installed over v0.15.4 by `ditto`.
  Read after the install: CFBundleShortVersionString `0.15.5`, CDHash `8d8c645cd2894eb575d73060e686a78bb4781ff3`, TeamIdentifier
  `S7U223QWXJ`, designated sha256 `68d712d0b6d7…` (equal to v0.15.3 and v0.15.4), `spctl` Notarized Developer ID, `stapler
  validate` worked. Launch ordinals: launch 1 is v0.15.4; launches 2 and 3 are v0.15.5. Between `1a9c98e22e` and `db0b192fdf`
  the only Required-literal emitter file a commit touched is `src-tauri/crates/gamelib-legendary/src/mirror.rs` (row D1,
  re-checked there). Recorded in `91-VALIDATION.md` "## Signed builds (91.2)".
- **The two identities must match** (same Authority chain, same TeamIdentifier, same designated requirement), so the Keychain
  ACLs the base build wrote for the app's other stores apply to the 91.2 build unchanged. Plan 91.2-25 recorded the equality
  against the installed v0.15.3: Identifier `com.gamelib.shell`; Authority `Developer ID Application: grayson mitchell
  (S7U223QWXJ)`, `Developer ID Certification Authority`, `Apple Root CA`; TeamIdentifier `S7U223QWXJ`; the `designated =>` line
  sha256 `68d712d0b6d7e715a10a8e79e81b6a50faf2098af411591169238f56d7888b91` on both. The gate re-checks the base's side before
  the install (`codesign -d -r- /Applications/GameLib.app | grep '^designated' | shasum -a 256`) and the 91.2 build's side
  after it. A different identity makes a Keychain prompt, or its absence, prove nothing about Phase 91.
- A dev build (`pnpm tauri:dev`, which uses the dev vault and never touches the Keychain) or an unsigned build scores item 1
  `blocked` (D-08), and nothing else stands in for it. Items 2 to 4 also run on the signed 91.2 build only, in one session.
  Items 5 and 6 need no build.
- Launch ordinals below (launch 1, launch 2, ...) count launches of the Phase 91.2 build only. The launches of the base build
  in the run order are not numbered.

## Deliberate behaviour changes

Each is one line, with the decision that makes it deliberate. None is a regression when observed.

- The Epic status check counts `major_outage` as offline, where the TypeScript counted only the literal `major`; `partial_outage`,
  `degraded_performance` and `under_maintenance` do not count (D-27).
- A move's final delete of the old folder goes through `gamelib-safety` and refuses when the folder's class is Unknown, where
  the TypeScript removed it with a bare recursive remove (D-30).

## Named inputs

The operator named N1 to N3 in discussion (D-33, D-34) and chooses N4 at the gate (D-35); Claude writes them here and into
`"$S/notes.log"` and into the item result before the run starts. Nothing is touched until each input an item needs is named. An
input the operator cannot name scores the half of the item that needs it `blocked`, with the gap named.

- **N1, the small free title (items 2 and 3, and item 1's kill if it is slow enough):** `title: Our Free World Demo
  appName: a65a0afe57db4cd1ae1d3f38e5c536a2` (D-33; a Windows build of about 139 MB, the title the 91 capture used, in
  `CAPTURE_TITLE.json`). Item 6 confirms it or names another. It must be free, small, launchable and not already installed (Test 6
  positive observable: its game page shows Install, and `grep -c '<appName>'` of `legendaryConfig/legendary/installed.json`
  prints 0; preflight re-checks it).
- **N2, the native macOS Epic title (item 2's first launch):** `title: SOMA  appName: Emu` (D-34). Already installed, a native
  macOS build (its per-game log header reads `Native? true`). The gate only launches it.
- **N3, the Windows Epic title on CrossOver (item 2's second launch):** `title: Trash Goblin
  appName: 54f7949350c949c6a2c47f12e7b15636  bottle: GameLib-legendary-54f7949350c949c6a2c47f12e7b15636` (D-34). Already
  installed, a Windows build that runs under CrossOver. The gate only launches it; it never installs, moves or uninstalls it.
- **N4, the kill title (item 1's kill -9):** chosen by the operator at gate time (D-35) from the preflight shortlist of owned,
  not-installed titles of roughly 2 to 5 GB (names and sizes only, recorded in `notes.log`); `title: The Outer Worlds: Spacer's
  Choice Edition  appName: cb3bf7ba89574a66ae3b795e039d4dbc` (operator's choice at the gate, 54 GB, outside the 2 to 5 GB
  guidance; recorded in `notes.log` 2026-12-11T04:48Z). Claude never picks it. It is removed after the kill. If no title is slow enough the kill
  half of item 1 is `blocked` with that gap named (Structural Reachability Review, Test 2), and the rest of the item is still
  scored.
- **N5, the pending update (item 3's update half):** `none` (D-36). The update half of item 3 is `blocked` with the gap named, and
  the update flow stays pinned by its synthetic transcript and goldens (D-02). It does not hold the gate or STO-01.

## Preflight

Record each result in `"$S/notes.log"` before launch 1. Record process names, counts, found or absent, file names, hashes and
`~` paths only; never a token, an account id, a display name, a cookie value or an exchange code.

- **P1** session directory, created once: `S=/tmp/gamelib-gate-91-$(date -u +%Y-%m-%dT%H:%M:%SZ); mkdir -p "$S"`. Everything
  this contract copies or captures goes under `$S`. Captures stay under `/tmp` and are never committed.
- **P2** exactly one GameLib instance before every launch, and none while any file is copied: `pgrep -fl
  'gamelib-shell|GameLib\.app|build/main/sidecar\.js'` prints nothing and `pgrep -f -- '--gamelib-reaper'` prints nothing
  before the launch. A leftover process is quit or killed by pid and the check re-run. Also `pgrep -fl 'legendary'` prints
  nothing before each install or move, so no earlier legendary run is still going.
- **P3** the copies, with the app closed (P2 first), on the base build and before any item touches a file:
  - `mkdir -p "$S/p3"`; `ditto` of `~/Library/Application Support/gamelib/legendaryConfig/legendary/installed.json` (install
    paths only), of `~/Library/Application Support/gamelib/store_cache/legendary_*.json` (the files by name) and of
    `~/Library/Application Support/gamelib/legendary_store/config.json` into `"$S/p3/"`, keeping their names.
  - `user.json` holds the Epic tokens, so it is never copied anywhere: record only `ls -la` of
    `~/Library/Application Support/gamelib/legendaryConfig/legendary/user.json` (present or absent, size, mtime) into
    `notes.log`. Its restore path is item 4's own sign-in.
  - `ditto` of `~/Library/Application Support/gamelib/GamesConfig/<appName>.json` for each of N1 to N4 that exist, and of
    `~/Library/Application Support/gamelib/store/timestamp.json`, into `"$S/p3/"`.
  - `ls -la` of each named installed title's install folder top level, and `ls -la ~/Library/Logs/GameLib/games/` into
    `"$S/p3/listings-before.txt"`.
  These copies are the restore path for every item.
- **P4** the baseline, taken with the app closed and the base build still installed, saved to `"$S/baseline.txt"`: a `shasum -a
  256` of each file copied in P3 (never of `user.json`), the count of entries in `installed.json`
  (`node -e 'console.log(Object.keys(require(process.argv[1])).length)' <path>`, a number only), the `legendary_library`
  entry count by the same method, the three keys `firstPlayed`, `lastPlayed`, `totalPlayed` of N2's and N3's entries in
  `store/timestamp.json` (ISO strings and integer minutes only), and `ls -la` of
  `~/Library/Application Support/gamelib/legendaryConfig/legendary/tmp/` (legendary keeps its resume data there; file names and
  sizes only).
- **P5** the Epic premise on the base build, positive observable, never an empty store: with the base build launched once by the
  operator, the Login screen's Epic tile reads connected, the Library shows Epic titles including N2 and N3, and N1's game
  page shows Install. Recorded as one word per observation (connected, library, installable). If Epic is signed out or
  `expired` on the base build the operator signs in once now as ordinary use, then quits, and P2 is re-run. P3 and P4 are taken
  AFTER P5.
- **P6** the CrossOver premise for N3, with a timeout: `CX_BOTTLE=<bottle> timeout 20 wine --demo-status` (as the 88 gate and
  Phase 87 do), and the result recorded as one word. A trial that has expired scores item 2's Windows half `blocked`.
- **P7** the EOS overlay premise for item 4: the Store Settings EOS panel reads "The EOS Overlay is not installed" and offers
  Install, read on the base build before anything is changed. If the overlay is already installed, item 4's install half is
  `blocked` for that reason and the update check and the remove are still scored; the operator does not remove it by hand to
  manufacture the premise.
- **P8** the Keychain inventory without reading any secret: `security find-generic-password -s com.gamelib.launcher
  >/dev/null 2>&1 && echo found || echo absent`. Never add `-w` or `-g`: they print or fetch the secret and can raise the very
  dialog item 1 watches for. Epic keeps no Keychain item of its own (its tokens live in `user.json`), so this is a control for
  the app as a whole: found means a slot exists that a changed signing identity or a stray read at boot could prompt for;
  absent means item 1's no-prompt half is weak evidence and the result says so.
- **P9** the known-fix premise for N3 (91-RESEARCH Pitfall 12, the scanner-gate lesson): read N3's game page GameLib fix row
  and `ls -la` of `fixes/local/` and `overlays/` under the gamelib profile, and record whether a tier-1 or tier-2 fix applies
  to N3. A fix that pre-empts the launch path is recorded, and the operator decides whether to name another title; the
  catalogue `src/common/knownFixOverlayCatalogue.json` ships one overlay, `gst-libav-1.24.13`, for CrossOver on macOS.
- **P10** how the network is turned off and on, for item 5 only: the Wi-Fi menu, or `networksetup -setairportpower <interface>
  off` and `... on` (use the interface `networksetup -listallhardwareports` reports). Item 5 follows the offline rule: the
  network is off only for the one capture command, then on, then the operator reports back, because the operator needs the
  network to talk to Claude.

## Tests

### 1. Upgrade survival on the signed build
expected: On the signed 91.2 build installed over the latest signed build (v0.15.3 at gate time; latest signed -> 91.2 build; matching identities), the first launch shows Epic signed in with no Keychain prompt (zero SecurityAgent events in `keychain-1.log` and none in the screen recording), the library, the installed games and each named title's per-game settings equal the P3 and P4 records, and a `kill -9` of the GameLib app pid sent inside an install's download phase (progress above 0 percent and below 100) reopens with that game incomplete and resumable (its Install action continues from a non-zero percent); after the sidecar's READY line `gamelib.log` carries exactly one `legendary library mirror: full frame sent` line (a second is a finding, D-53), no `legendary library mirror: snapshot timeout` line, and the native-path line for `getUserInfo` (amended 2026-12-11 by the operator's decision on gap G-91-1-D3D5: the `isLoggedIn` and `getEpicGamesStatus` lines are IMPOSSIBLE, rows D3 and D5, because nothing in the app calls those channels; never scored); a dev or unsigned build scores this item blocked.
result: pass — scored on the last run (run 2, launches 2 and 3, signed v0.15.5, 2026-12-11), re-scored 2026-12-11 from the same evidence after the operator amended rows D3 and D5 to IMPOSSIBLE (gap G-91-1-D3D5, resolved): first scored issue because `isLoggedIn answered on the native path` (D3) and `getEpicGamesStatus answered on the native path` (D5) count 0 in every launch (1 to 5), and neither channel name appears in any log, because nothing in the shipped app calls either channel (no renderer, preload consumer or sidecar caller at `db0b192fdf`; the preload's `isLoggedIn` invoker in `src/preload/api/helpers.ts:25` has no caller). D-53's intent, that these channels are not answered by the sidecar, holds: the sidecar registers neither. Every half of run 2 the amended text asks for passes: signed in (`getUserInfo answered on the native path` 1 per launch, `[signInProbe] legendary outcome=healthy`, `Game list updated, got 20 games & DLCs`, operator: Epic titles shown, no `snapshot malformed`, `runner binary not found` or `Epic is Offline`); no Keychain prompt (`keychain-1.log`, launch 1 on v0.15.4 over v0.15.3, and `keychain-3.log`, launch 3, hold 0 SecurityAgent-process lines across 24,566 and 38,532 lines of securityd-subsystem traffic, `gamelib-shell`'s own 2 Security-init lines in each; launch 2, the first v0.15.5 boot, had no live capture and no recording (DEVIATION: the operator opened it before the capture started), and `/usr/bin/log show` over 17:40 to 21:12 local, run after the session, found 0 SecurityAgent events and 0 keychain-prompt messages while it did hold launch 2's own `gamelib-shell` Security-init lines (pid 29440); the operator saw no prompt at any point); state equal to P3/P4 (base3): `installed.json` sha256 `cb485cb0…`, GamesConfig `Emu` `95bbc89b…` and N3 `bb75e349…`, `legendary_store/config.json` `48300448…` equal base3 byte for byte, read at session end, entries 2, `legendary_library` 20; kill -9 (launch 2): N4 install, 19 progress lines, kill of pid 29440 at `0.46%/248.05MB`, `legendary/tmp` then held `cb3bf7ba89574a66ae3b795e039d4dbc.resume`, N4's folder present, no orphan process; launch 3 auto-resumed, first line `Progress for The Outer Worlds: Spacer's Choice Edition: 0.16%/6.54MB` (above 0; legendary counts completed files only, so below the pre-kill 0.46%), operator: progress bar with Pause and Cancel; D1 `legendary library mirror: full frame sent` exactly 1 per launch (`rev=2 games=0`, finding, todo), D2 snapshot lines 0, C14 0 and 0, `:idle-timeout` 0, `legendary_extra_info:timeout` 0; screen recording `~/Desktop/Screen Recording 2026-12-11 at 8.42.55 PM.mov` covers launch 2 from the N4 install onward only (DEVIATION). Run 1 (launch 1, signed v0.15.4 over v0.15.3, 2026-12-11): issue — no Epic titles (`legendary library mirror: snapshot malformed` on a null `manifest_path`, `runner binary not found` 2, `Epic is Offline` 1, D3/D5 also 0), sent to D-39 and fixed by 91.2-32; `keychain-1.log` clean.

### 2. Install, launch and uninstall through the download queue
expected: On the signed 91.2 build, the small free title N1 installs through the download queue (progress reaches 100 percent and the title reads installed), the native macOS Epic title N2 and the Windows Epic title N3 on CrossOver each start from Play and run, each per-game log carries the launch header and the game's own output and `totalPlayed` and `lastPlayed` in `store/timestamp.json` move at exit (88 D-29), and N1 then uninstalls with its install folder gone and its entry back to not installed, the per-game logs archived before the uninstall.
result: pass — launch 3, signed v0.15.5, 2026-12-11. N1 (`a65a0afe57db4cd1ae1d3f38e5c536a2`): `Installing a65a0afe57db4cd1ae1d3f38e5c536a2: legendary install …` 20:52:18, 11 progress lines to `100%/138.60MB` 20:52:31, `Finished installing a65a0afe57db4cd1ae1d3f38e5c536a2` 20:52:32, `installed.json` 2 to 3 entries (C1, C2). Verbose logs were already on for N2 and N3 (preflight). N2 SOMA (`Emu`) from Play 20:56:13 (`Launching SOMA (Emu)`), quit about 20:56:33; per-game log `game-Emu-launch-3.log` carries the header (`Launching "SOMA" (legendary)`, `Native? true`) and the game's own output (a `Soma[…]` process line), 0 ERROR lines. N3 Trash Goblin from Play 20:58:06 under CrossOver 26.3.0.39832 (`engine=crossover … reason=cx-healthy`), window raised, quit 20:58:35, no wineserver left; `game-54f7949350c949c6a2c47f12e7b15636-launch-3.log` carries the header (`Native? false`) and Unity's own output, 0 error lines. `store/timestamp.json`: N2 `lastPlayed` 2026-12-10T05:49:39Z to 2026-12-11T07:56:33Z, `totalPlayed` 13 to 13 (a 20-second session: the Rust session end writes round(13 + 0.33) = 13, so the write ran and the total is correct); N3 `lastPlayed` 2026-11-30T05:00:20Z to 2026-12-11T07:58:35Z, `totalPlayed` 49 to 50. Per-game logs archived before the uninstall; N1 was never launched (its install log archived). Uninstall 21:01:12 (`Uninstalling a65a0afe57db4cd1ae1d3f38e5c536a2: legendary uninstall … -y`, `Finished uninstalling`), N1's folder `DemoOurFreeWorld301a6` gone, `installed.json` back to 2 entries (C7).

### 3. Update, repair, move and import
expected: With N1 installed again, an update (when N5 names a pending one) clears its "update available" text and the text stays cleared after a quit and relaunch, Verify (repair) finishes with the game still launching, Move to a new folder leaves the game launching from the new folder with the old folder gone, and after N1 is uninstalled with a `ditto` copy of its folder kept, Locate existing installation on the not-installed N1 adopts that copy as installed.
result: pass — scored on the last run (run 2, launch 4, signed v0.15.5, 2026-12-11; launch 5 was only N1's final uninstall), which re-ran the install, Verify with a launch, and Move with a launch (gap G-91-3-LAUNCH, resolved). "Still launching" is read as GameLib's launch path reaching the game's own process from the current install folder, and that holds both times; the title itself does not reach its title screen under CrossOver 26.3 in either launch (a game-compatibility finding, todo, not a GameLib defect). Install 21:23:51 to `Finished installing a65a0afe57db4cd1ae1d3f38e5c536a2` 21:24:03. Verify: `Repairing … -y --skip-sdl` 21:24:37, `Finished repairing a65a0afe57db4cd1ae1d3f38e5c536a2` 21:24:39 (C4). Play after Verify: `Launching Our Free World Demo (a65a0afe57db4cd1ae1d3f38e5c536a2)` 21:24:48, `engine=crossover build=26.3.0.39832 reason=cx-healthy`, legendary launch 21:25:07; per-game log `game-a65a0afe57db4cd1ae1d3f38e5c536a2-launch-4.log` carries the header (`Native? false`, installed in `~/Games/GameLib/DemoOurFreeWorld301a6`) and the game's own output (`Godot Engine v4.7.1.stable…`), the game processes `winewrapper.exe` and `Our Free World Demo.exe` ran, then `wine: Unhandled page fault on read access to 0000000000000000`; the operator saw a fatal error and no title screen; `raiseWineGameWindow … no window to raise`; the session ended 21:25:36. Move to `~/Games/GameLibMoveTest`: `Moving Our Free World Demo to <path>` 21:27:30, `Finished Moving Our Free World Demo` under `[Backend]` 21:27:35, `legendary move … --skip-move`, `Finished moving … to ~/Games/GameLibMoveTest.` (C5), the old folder gone, `installed.json` `install_path` updated, `Left the old install folder in place` 0. Play after Move 21:27:41 (legendary launch 21:27:47): `game-a65a0afe57db4cd1ae1d3f38e5c536a2-launch-4b.log` reads installed in `~/Games/GameLibMoveTest/DemoOurFreeWorld301a6`, the same Godot output and the same page fault, so Move changed nothing about the launch; Verify had already found every file sound. This is the first time N1 was ever launched in GameLib, so there is no earlier launch to compare; the crash is inside the game, after its engine started, and identical before and after Move. Import was scored in run 1 (below) and not re-run. Update half: blocked, N5 `none` (D-36, a named input gap that does not hold STO-01; C3 not scored). After the run: uninstall 21:28:33 (`Finished uninstalling`, launch 5), `installed.json` sha256 equal to base3 again, `~/Games/GameLibMoveTest` removed. Run 1 (launch 3, 2026-12-11): issue — the expected text's two launch checks were not run, so "Verify finishes with the game still launching" and "Move leaves the game launching from the new folder" have no evidence (no `Launching` line for N1 anywhere in `gamelib-launch-3.log`; the run order's step 4 lists no launch of N1, and N1 was not launched; gap G-91-3-LAUNCH). No product defect was observed: the rest passes on its literals. Reinstall 21:02:36 to `Finished installing` 21:02:49. Verify: `Repairing a65a0afe57db4cd1ae1d3f38e5c536a2: legendary repair … -y --skip-sdl` 21:03:12, `Finished repairing a65a0afe57db4cd1ae1d3f38e5c536a2` 21:03:14 (C4). Move to `~/Games/GameLibMoveTest`: `Moving Our Free World Demo to <path>` 21:03:52, `Finished Moving Our Free World Demo` under `[Backend]` 21:03:57, then `legendary move … --skip-move` and `Finished moving … to ~/Games/GameLibMoveTest.` (C5); `installed.json` `install_path` is `~/Games/GameLibMoveTest/DemoOurFreeWorld301a6`, the old folder is gone from `~/Games/GameLib`, and `Left the old install folder in place` counts 0. Import: N1's folder `ditto`-copied to `$S/import-src`, uninstall 21:05:05 to `Finished uninstalling` 21:05:06 (count 2), Locate existing installation, `Importing a65a0afe57db4cd1ae1d3f38e5c536a2.` 21:06:00 (logged twice, finding, todo) and `imported Our Free World Demo` 21:06:02 (C6), `installed.json` 2 to 3 with `install_path` the `import-src` copy, operator: the page shows Play. Update half: blocked, N5 `none` (D-36, a named input gap that does not hold STO-01; C3 not scored).

### 4. Sign-out, sign-in and the EOS overlay lifecycle
expected: Sign out from the Epic tile, then the Epic login shows Epic's credential form (it does not sign in by itself) and the archived `gamelib-launch-N.log` carries the cookie census with after-counts of zero and the post-clear verification line reporting 0 Epic-owned cookies remaining (that line is written only when every host's jar read was trustworthy; a `COULD NOT CONFIRM` Warning in its place, with a failed sign-out, scores as a failure and never as zero remaining), signing in again loads the library, and in Store Settings the EOS overlay installs, its update check reports a version and it removes (the update-info log line exists only while the overlay is installed, so the check follows the install), each leaving the panel reading installed or not installed as the step says.
result: pass — launch 3, signed v0.15.5, 2026-12-11. Sign-out 21:06:38 (`Logging out: legendary auth --delete`): storage census `localStorage=4, sessionStorage=0, indexedDB=0, caches=0, serviceWorkers=0` (C8); cookie census epicgames.com before `matched=7` (the positive control, `SUPPORTED_NONEMPTY`) and after `matched=0`, the other four Epic hosts 0 before and 0 after; `Epic cookie clear removed 7 cookie(s) across 5 Epic-owned domain(s)` and `post-clear verification — 0 Epic-owned cookie(s) remain across 5 domain(s)` (C9), `COULD NOT CONFIRM` 0; `user.json` absent after. Operator: the Epic login showed Epic's empty sign-in form (`[oauthLoginCapture] … nav host=www.epicgames.com`), it did not sign in by itself. Sign-in: `status=captured` 21:07:49, `login completed, library refresh triggered` 21:07:51, `Game list updated, got 20 games & DLCs` 21:07:54, `user.json` present. EOS (P7: not installed): Install confirmed, `Getting EOS Overlay install size` then `Installing EOS Overlay: legendary eos-overlay install -y …` 21:08:16, progress to `100%/247.00MB` 21:08:30; the install's own update check followed, `Updating EOS Overlay information: legendary status` 21:08:31 (C10), and `overlay_version.json` (written 21:08) holds a `buildVersion` string, which is the version the latest-version answer reports (the panel's version text was not written to `notes.log`, F9 not followed). The panel then offered Update rather than Check for updates (finding, todo): the operator's check at 21:08:40 ran Update, a size probe with nothing to download. Remove: `legendary eos-overlay remove -y`, `EOS Overlay removed` 21:08:48 (C11), `EOS Overlay removal refused` 0 (C12). Operator: the panel read installed after the install and not installed after the remove.

### 5. Network-down capture (D-04)
expected: With Epic signed in, the operator turns the network off, runs the one command `pnpm capture:legendary -- --case network-down` in a terminal, turns the network on again and replies "done", and the case `list-network-down` then reads `source: real` in its `meta.json` and is classified as the offline failure; the network is off for that one command only.
result: pass — 2026-12-11T03:43Z, no build: the operator turned the network off, ran the one command, turned it on and replied done; `list-network-down` `meta.json` reads `source: real`, `owedLive: false`, `stderr.networkFailure` 1, exit `login failed` (the offline failure); transcripts test 3 of 3 ok; commit `81c7cd1281`; the classify goldens read the real capture from `db0b192fdf` with unchanged answers.

### 6. Capture title confirmed (D-02)
expected: The operator confirms the default capture title recorded in `CAPTURE_TITLE.json` and 91-04's SUMMARY, or names another small free title; if another, the lifecycle captures are re-run for it with `pnpm capture:legendary -- --list` naming the case ids, then `pnpm exec jest --runTestsByPath src/backend/__tests__/legendaryFixtureRedaction.test.ts` and `cd src-tauri && cargo test -p gamelib-legendary --test transcripts` are re-run and pass.
result: pass — 2026-12-11T03:14Z: the operator confirmed N1 Our Free World Demo (`a65a0afe57db4cd1ae1d3f38e5c536a2`) as the capture title (D-33), so no capture was re-run.

## Run order

Items 5 and 6 first: they need no build and no gate session. Reply words are "done" or "next", never the word that ends the Claude
session. Then P1 and P2, P5 (on the base build: sign in to Epic if not signed in and let the library load), then P3, P4, P6, P7,
P8 and P9 on the base build with the app closed. Then install the signed 91.2 build over it (same path, `/Applications/GameLib.app`,
identities matched per `## Builds under test`). Then:

1. **The first launch of the 91.2 build is item 1's no-prompt observation**, with the Keychain capture and a screen recording
   already running before the app is opened (`## Evidence capture`). The operator opens GameLib, does nothing for 30 s, then
   opens the Library. Nothing else is driven in this launch until the observation and the library, installed-games and
   per-game-settings comparisons against P3 and P4 are recorded.
2. **Item 1's kill -9** in the same launch: start the install of N4 from the game page, wait until `gamelib.log` shows a
   progress line above 0 percent, then kill the GameLib app pid; archive the logs (`## Evidence capture`), record
   `ls -la` of `legendaryConfig/legendary/tmp/` and N4's install folder, then reopen as launch 2 and read the game page and
   the Install action. This is launch 2, so item 2 onward runs in launch 2 onward and the ordinal of each result is recorded.
3. **Item 2**: install N1, launch N2 (turn Verbose logs on for N2 and N3 in the Advanced tab first and record that it was off),
   archive N2's per-game log, launch N3, archive its log, and archive N1's own log too if N1 was launched; only then uninstall N1.
4. **Item 3**: install N1 again; update (if N5 names one) and then quit and relaunch to read the badge; Verify; Move; `ditto` N1's
   install folder to `"$S/import-src"` and uninstall N1; then Locate existing installation on N1 and read the result.
5. **Item 4 last**, because it signs out and wipes the Epic session: the Epic tile's sign-out, archive `gamelib.log`, open the Epic
   login and record what it shows, sign in again, then the EOS install, update check and remove from Store Settings. If the first
   sign-out's census reports a before-count of zero on every host (the jar was already empty, Test 6), sign in and out once
   more so the second sign-out clears a jar that held cookies, and score the wipe from that second census.

The restore step for each item is the P3 copy of what it touched, taken with the app closed (P2 first), and the operator
decides whether to restore.

## Summary

total: 6
passed: 6
issues: 0
pending: 0
skipped: 0
blocked: 0

Scored by plan 91.2-26 Task 3 on 2026-12-11. The first scoring had items 2, 4, 5 and 6 passing and items 1 and 3 as issues
(see `## Gaps`). The operator then chose option A for both gaps: rows D3 and D5 were amended to IMPOSSIBLE and item 1 was
re-scored from the same evidence, and item 3's launch checks were re-run on v0.15.5 (launch 4). All six now pass. Item 3's
update half is blocked for N5 `none` inside the item (D-36), which does not hold STO-01, and it is not counted as an item.
STO-01 is Complete. The gate record, with the D-51 measurement, is `91.2-VALIDATION.md` "## Gate (91.2)".

Carried, and not holding STO-01: 91-UAT test 5 (the Windows host check) goes to Phase 99 (D-44); 91.2-23's old-folder delete
guard (`knownInstalls`, refusing to delete a folder that holds another store's install) is proven only by replay with a
scripted mover, and a live move over a folder holding a GOG install is a named Phase 99 live check (this gate touches only named
titles).

## Gaps

- gap_id: G-91-1-D3D5
  truth: "Item 1: gamelib.log carries the native-path lines for isLoggedIn, getUserInfo and getEpicGamesStatus (D-53)"
  status: resolved
  reason: "D3 and D5 count 0 in launches 1, 2 and 3: nothing in the app calls the isLoggedIn or getEpicGamesStatus channel, so 91.2-31's REACHABLE covered the emitter and registration but not a caller; D4 (getUserInfo) is present once per launch"
  severity: major
  test: 1
  resolved_by: "operator decision 2026-12-11 (option A): rows D3 and D5 amended to IMPOSSIBLE, item 1 re-scored pass from the captured evidence; the dead channels' cleanup is todo 2026-12-11-epic-isloggedin-and-getepicgamesstatus-native-channels-have-no-caller.md"
  resolved_at: 2026-12-11
- gap_id: G-91-3-LAUNCH
  truth: "Item 3: Verify finishes with the game still launching, and Move leaves the game launching from the new folder"
  status: resolved
  reason: "N1 was not launched after Verify or after Move (the run order's step 4 lists no launch); Verify, Move and import pass on their literals"
  severity: medium
  test: 3
  resolved_by: "operator re-run 2026-12-11 (option A), launch 4 on v0.15.5: Verify and Move each followed by a launch that reached the game's own process from the current folder; item 3 re-scored pass"
  resolved_at: 2026-12-11

## Structural Reachability Review

Authored by 91-01 on 2026-11-28 against the tree at `105710eb4` (branch `phase/91-epic-legendary-runner`), before any Phase 91 code
plan runs. REACHABLE means the surface exists in current source and the gesture can be performed; CONDITIONAL means it depends
on code a later plan writes or on external state; IMPOSSIBLE means it cannot be performed. No row is IMPOSSIBLE (at gate time the Required-literal rows D3 and D5 were amended to IMPOSSIBLE; see `## Required literals`). Findings that
changed the contract are marked **amended** and are already applied above (named inputs N4 and N5, preflight P5 to P10, the
kill step in the run order, the second sign-out remedy). All seven defect-class tests of
`.claude/skills/spike-findings-gamelib/references/live-gate-contract-authoring.md` Section 2 are applied below. The review
covers items 1 to 4 (the scored items) and the preconditions P5 to P10; items 5 and 6 are owed steps that run no build, and their
rows say so.

### Test 1: origin and scheme reachability

| Item or precondition | Surface it names | What it asks for | Verdict | Evidence |
|---|---|---|---|---|
| Item 4, sign in | the Epic login window | loads `https://www.epicgames.com/id/login?responseType=code` through the login window | REACHABLE | `src/frontend/screens/WebView/loginRoutes.ts:44-45` (`EPIC_LOGIN_URL`), used at `useTauriOAuthLogin.ts:202`; the shell rejects any non-`https` scheme before a window is built (`login_window_parse_url`, `src-tauri/src/login_window/humble_helpers.rs:32-38`, the arm's only gate), and this URL is `https` |
| Item 4, sign out | the storage-clear window and the cookie sweep | the wipe loads the same origin to clear its storage | REACHABLE (re-checked at `1a9c98e22e` by 91.2-31) | Rust emitter's origin `src-tauri/crates/gamelib-legendary/src/auth/mod.rs:21` (`EPIC_LOGIN_ORIGIN`, `https://www.epicgames.com/id/login?responseType=code`), used at `src-tauri/crates/gamelib-legendary/src/auth/wipe.rs:114` (`clear_storage`); the shell's `ShellLoginWindow::clear_storage` (`src-tauri/src/humble_login.rs:218`) passes `login_window_parse_url` (`src-tauri/src/login_window/humble_reveal.rs:49`), the `https`-only gate (`humble_helpers.rs:33`); the origin is `https` end to end (D-10 holds). The deleted `user.ts` no longer exists |
| Items 1, 2, 3 | legendary against Epic's service and CDN | install, update, verify and import reach `https` hosts inside the legendary binary | REACHABLE | no fixture, DummyStore or `http://` origin appears in any item; the Epic tab's `Download no HTTPS` setting (`StoreSettings/index.tsx:92`, Advanced) is a setting the gate never turns on, and the operator confirms it reads off before item 2 (a Test 6 premise recorded in `notes.log`) |
| Item 4, EOS | legendary's overlay download | `eos-overlay install` fetches the overlay over `https` | REACHABLE | no `http://` input; the install runs inside the legendary binary |
| Launch preflight | Epic status check | `https://status.epicgames.com/api/v2/components.json` | REACHABLE | `src-tauri/crates/gamelib-launch/src/prepare/epic.rs:30` (`STATUS_URL`); an unlisted or unreadable component is treated as unknown and the launch proceeds online (the delta `epic-status-unlisted-service-is-unknown`, quick 261128-twz), so it cannot block item 2 |
| Item 5 | `pnpm capture:legendary -- --case network-down` | a command that runs with the network off | REACHABLE | the capture tool is written by plan 91-03; it needs no network of its own, the failure it records is legendary's |

Nothing here is rejected by an https-only gate.

### Test 2: concurrency reachability

- **Item 1's kill must land while an install is in flight.** An install whose download phase is shorter than the operator's reaction
  proves nothing: the kill would land after `done` and the item would pass vacuously. The item therefore names a slow title (N4,
  at least 60 seconds of moving progress), the runner starts the install, waits until `gamelib.log` shows a progress line above 0
  percent, and only then kills the GameLib app pid (not the reaper) from a terminal. If no title is slow enough the kill half is
  `blocked`. **Amended:** N4, the step-2 wording in the run order, and the P4 `legendary/tmp` listing before and after.
- **Items 2 and 3 are single-flight on the game page.** Move, Verify, Update and Uninstall are gated while another long action
  on the title runs or while it is playing (`useUninstallActions`, `actions/installActionGates.ts`, the disabled reasons rendered
  by `gateReasonText`), so each step is started only after the previous one reads idle. N2 and N3 are closed before N1 is uninstalled.
- Item 4's Epic login window is a native WKWebView sheet over the main window; nothing else is driven while it is up, and the
  sign-in is one gesture sequence with no concurrent login trigger. The other tiles are disabled while it is up (`Login/index.tsx`
  `disabled={oldMac || loginInFlight}`).
- Item 4's EOS steps are sequential on one panel: install, then check for updates, then remove, each started when the previous
  button state has cleared (`EosOverlay.tsx` swaps which buttons render on the installed and installing state).

### Test 3: log-line emitter reachability, with the sink clause

See `## Required literals` for the per-row table. The partition after 91.1: the legendary behaviours are Rust, so their lines are
Rust crate diagnostics or `shell_log` lines. Crate diagnostics (the in-repo crates through the tracing and `log` bridges in
`gamelib-log`) reach `~/Library/Logs/GameLib/gamelib.log` only, under a mapped prefix; `shell_log` lines reach `gamelib.log` as
`[Shell]` and, on a `pnpm tauri:dev` run, also the terminal. A signed build launched from `/Applications` has no terminal, so
**every required line is read from the archived `gamelib-launch-N.log`, never from the sidecar's stdout and never from a terminal
transcript**, and the sidecar's `console.*` calls reach nothing. The transcript is `"$S/notes.log"`, written by hand. At the 91.2
build head every emitter named in `## Required literals` is a Rust crate line through `LegendaryCtx::log` or `log_as`, or a `shell_log`
line, and each reaches `gamelib.log` (crate lines as `[Legendary]`, the move's finish line as `[Backend]`, shell lines as `[Shell]`);
the sink chain is recorded in `91.2-VALIDATION.md` "## Contract re-check (91.2 build head)". Item 4's cookie census line is the
**Rust** emitter's (`src-tauri/crates/README.md` section 7: each item names the line that proves the Rust path ran): storage census
`src-tauri/crates/gamelib-legendary/src/auth/wipe.rs:120`, per-host cookie census `wipe.rs:277`, clear total `wipe.rs:291`,
post-clear verification `wipe.rs:370`. No census text exists in surviving TypeScript, so a census line can only come from the Rust
path (the sign-out reaches it through the sidecar handler `src/backend/sidecar/runnerAuthFlowRegistration.ts:208`, `rustInvoke`
`legendary_logout`, `src-tauri/src/rust_dispatch.rs:399` and `legendary_dispatch.rs:407`). A crate that writes through a context logger
the shell never wires would drop its lines silently (Phase 87 measured exactly that), which is why 91.2-31 re-read the sink chain.
Three observations carry no log line and are scored by looking: the Keychain prompt, the credential form in the login window, and
the Store Settings panel text.

### Test 4: absence-observability

| Absence required | Kind | Why it can or cannot fail |
|---|---|---|
| Item 1: no Keychain prompt across the first launch of the 91.2 build | falsifiable only by observation with a positive control | `keychain-1.log` (`/usr/bin/log stream` over `SecurityAgent` and `securityd`) and a screen recording run across the whole launch, started before the app opens and stopped after it quits, both times written to `notes.log`; a prompt WOULD put a SecurityAgent event in the capture and a dialog on screen. The positive control is P8 (a GameLib slot exists that a changed identity could break) and matching identities. Epic itself has no Keychain item, so this is a whole-app property over boot, and the result says so |
| Item 4: no Epic session cookies left after sign-out | falsifiable | the census line prints before and after counts per host and the post-clear verification line prints the residual total; a regression that left a cookie prints a non-zero after-count (the TypeScript throws at that point). The positive control is Test 6's before-count above zero: an after-count of zero over a before-count of zero proves nothing |
| Item 4: `EOS Overlay removal refused` must be ABSENT in the remove step | falsifiable | REACHABLE (91.2-31): the Rust twin `src-tauri/crates/gamelib-legendary/src/eos.rs:368-372` logs it whenever `confirmed != Some(&Value::Bool(true))`; the renderer's Remove passes the literal `true` (`src/frontend/screens/Settings/sections/StoreSettings/EosOverlay.tsx:201`) and the native handler `eos_remove` (`src-tauri/src/legendary_native.rs:422`, registered `src-tauri/src/native_router.rs:772`) reads it at `:401-402`, so the refusal case logs and its absence is meaningful |
| Item 2: the uninstalled title's install folder is gone | falsifiable | `ls -la` of the folder before (P3 listing) shows it present and after shows it absent; a no-op uninstall leaves it |
| Item 3: the old folder is gone after the move | falsifiable | same listing; a refusal from the `gamelib-safety` delete (D-30, the Unknown-class refusal) leaves the old folder in place and shows as a failure, which is the item's finding |
| Item 1: library, installed games and per-game settings unchanged by the upgrade | falsifiable | `shasum -a 256` of the P3 files and the entry counts before (P4) and after; the comparison covers only files the first launch alone could have rewritten, and the move and import of item 3 run after it |
| Item 1: no orphan `legendary` process after the kill -9 | recorded, not scored | `pgrep -fl legendary` after the kill is recorded; the Helper-class kill-on-close should have ended it, but D-08 does not require it, so it is an observation and not a pass condition |
| Item 5: the network is off for the one command only | structurally guaranteed by the operator's off, run, on, report order, not a live discovery | recorded as confirmation of an existing structural guarantee, not as a measurement |

### Test 5: requirement-interaction reachability

Reduction applied: every state-mutating step (M) against every evidence-bearing one (N), not the full cross product.
M = 11: (m1) installing 91.2 over the latest signed build; (m2) `kill -9` of the app; (m3) a relaunch (every quit and reopen, including the one that
reads the update badge); (m4) the uninstall; (m5) the move; (m6) the import; (m7) the sign-out; (m8) the sign-in; (m9) the EOS install;
(m10) the EOS remove; (m11) the network off and on (item 5 only).
N = 7: (n1) the P3 and P4 copies and hashes; (n2) the per-game logs; (n3) the `gamelib.log` lines; (n4) the `installed.json` presence and
entry count; (n5) the library view; (n6) the census line; (n7) the Keychain observation (`keychain-N.log` and the recording).
**77 pairs considered** (11 x 7). **10 pairs flagged**, with their resolutions:

- F1: m3 x n3. A relaunch rotates `gamelib.log` to `.old` on the first write of the new launch, so launch N's evidence is gone
  unless archived first. Resolution: `gamelib.log` is archived as `gamelib-launch-${N}.log` before each relaunch (`## Evidence
  capture`), and a title's per-game log is archived before its next launch for the same reason.
- F2: m7 x n1, n5. Sign-out deletes the stored user info and clears the library cache (`clearCache('legendary')` in the wipe's
  credential cleanup), so any P3 or library comparison made after it is invalid. Resolution: items 1 to 3 run before item 4, and
  after item 4's sign-in the library is read for what loaded, never compared byte for byte with P3.
- F3: m4 x n2, n1. Uninstall removes the install, so a launch log or an install-folder listing read after it describes nothing.
  Resolution: item 2 archives N2's, N3's and N1's per-game logs and takes the install-folder listing before it uninstalls N1.
- F4: m5 x n4. A move rewrites the title's `install_path` in `installed.json`, so a byte comparison of that file after the move
  would fail. Resolution: item 1's comparison runs before any move, and item 3 scores the move by the new path, the old folder gone
  and the launch, never by `installed.json` bytes.
- F5: m2 x n3, n4. A `kill -9` leaves the app's last log lines possibly unflushed and the next launch rotates the log. Resolution: the
  log is archived immediately after the kill and before the reopen, `legendary/tmp` and N4's folder are listed before the reopen,
  and the reopen is a numbered launch.
- F6: m1 x n3, n7. The first launch of 91.2 rotates the base build's `gamelib.log` to `.old`, and a Keychain capture that starts after
  the app opens misses the very read item 1 is about. Resolution: the base build's `gamelib.log` and `.old` are archived as
  `preexisting-gamelib.log*` before the first 91.2 launch, and the capture and the recording start before the app is opened.
- F7: m6 x m4, n4. Import needs a folder that uninstall would have deleted. Resolution: N1's install folder is `ditto`-copied to
  `"$S/import-src"` before the uninstall that precedes the import, and the import is scored by the `installed.json` entry count
  rising by one against the count taken just before it.
- F8: m8 x n1, n5. A successful sign-in triggers a library refresh that rewrites the `legendary_*` caches, so a P3 comparison after
  item 4 is invalid. Resolution: item 4 is last and its evidence is the library view and the log, not P3.
- F9: m10 x n5. Removing the overlay clears the panel's version text. Resolution: the version and latest-version text are read
  and written to `notes.log` before the remove.
- F10: m3 x n7. Each relaunch can raise its own Keychain prompt. Resolution: the Keychain capture is restarted for every launch
  (`keychain-${N}.log`), and item 1 scores `keychain-1.log` while the others stay as evidence.

The other 67 pairs were considered and not flagged: m11 touches no evidence (item 5 runs first with no app open), m9 and m1 do not
overwrite n1, n2 or n6, and m8 does not overwrite n6.

### Test 6: pre-existing external-state reachability

| Item | External state its premise depends on | Preflight or in-run confirmation |
|---|---|---|
| 1 (signed in) | the base build's Epic session; the login window's WKWebView jar can hold a live session independent of `user.json` (F-34.4.2-16), so an emptied app-side store never proves signed out | P5: the Epic tile reads connected and the library shows account games; the positive observable that the sign-in is gone after item 4's sign-out is the credential form |
| 1 (no prompt) | a signing identity that matches the base build's, and a Keychain slot that could prompt | `## Builds under test` and P8; a dev or unsigned build, or an absent slot, scores the half `blocked` or weak and the result says which |
| 1 (kill) | a title whose download is slow enough to kill inside | N4 and the 60-second premise; a title that finishes first scores the half `blocked` |
| 1 (resumable) | legendary's resume data under `legendaryConfig/legendary/tmp/` [ASSUMED: legendary keeps a per-title resume file there; re-checked at `1a9c98e22e` by 91.2-31: GameLib sets the config location (`LEGENDARY_CONFIG_PATH` is `ctx.paths.config_dir`, `src-tauri/crates/gamelib-legendary/src/runner.rs:229-236`, derived `<appFolder>/legendaryConfig/legendary` at `ctx.rs:73`) and a `tmp` directory exists there on the operator's machine; no repo code names a resume file, so the file's name stays [ASSUMED], it is the binary's behaviour] | P4 lists the folder before and the run lists it after the kill; the observable that scores the item is the Install action continuing from a non-zero percent (the Rust progress parser keeps the download size across a cancel and resume, `src-tauri/crates/gamelib-legendary/src/parse/progress.rs:361`, so a resumed install's progress line starts above 0 percent) |
| 2 (Windows half) | the CrossOver trial not expired and the engine selecting CrossOver | P6 (`CX_BOTTLE=<b> wine --demo-status` with a timeout); expired scores the half `blocked` |
| 2 (output in the per-game log) | the title's Verbose logs setting on, and a title that prints at start | the operator turns Verbose logs on for N2 and N3 and records it was off (88 D-29 and the 88 gate's finding that a disabled writer drops the capture); a silent title scores header and playtime only |
| 2 (known fix) | a known-fix tier that pre-empts the Windows title's launch path (README section 9, the scanner-gate lesson) | P9 records the GameLib fix row and the `fixes/local/` and `overlays/` listing for N3; a fix that skips the path under test is recorded and the operator may name another title |
| 2 (N1 installable) | N1 free, not installed and not already owned in another state | P5's Install button and the `installed.json` count of N1 equal to 0 |
| 3 (update) | an installed title with a real pending update on the day | N5 and the Install tab's "update available" text; none scores the half `blocked`, and D-02 keeps the synthetic transcript as the proof |
| 3 (move) | enough free space on the target volume and a target folder the operator names | the operator names the folder at the step; a move onto a volume that is too full scores `blocked` |
| 4 (credential form) | the Epic sign-in surface asks for credentials once the jar is clear, and the account can complete Epic's own challenges | the positive observable is the form rendered in the login window; if the window auto-completes with no form the jar was not cleared and that is the item's finding, not a contract defect; a captcha or two-factor prompt is the operator's to complete |
| 4 (cookie census) | Epic cookies present in the WKWebView jar before the sign-out | the census before-count above zero on at least one host; all zero means the jar was already empty, the wipe half is not proven, and the second sign-out cycle in the run order creates the premise |
| 4 (login tile) | the Epic tile enabled (not an old macOS, no other login in flight) | `Login/index.tsx` `disabled={oldMac || loginInFlight}`; the tile reading enabled is the observable, and a disabled tile on an unsupported macOS scores the item `blocked` |
| 4 (EOS install) | the overlay not installed, and the EOS panel reachable (not "unavailable in this build") | P7: the panel reads "The EOS Overlay is not installed" with Install; an installed overlay scores the install half `blocked` and the update check and remove are still scored |

An emptied app-side store never proves an absent state: the positive observable for a signed-out Epic session is the credential
form in the login window, for a clear jar the census before and after counts, and for a missing overlay the panel's own text.

### Test 7: UI-level reachability, distinct from backend reachability

Each gesture was traced to the component that renders its control, in the state the item assumes.

| Item | Gesture | Component and what it does in that state |
|---|---|---|
| 1, 2 | start an install | the game page footer Install button (`GamePage/components/MainButton.tsx:373`) calls `openInstallGameModal({ action: 'install' })`; the modal queues the install and the Downloads screen shows its progress; the title must be not installed, and the button is disabled while another action runs (`MainButton.tsx` `disabledInstallButtons`) |
| 1 | read the incomplete state after the kill | the game page after a reopen (resolved by 91.2-31 at `1a9c98e22e`): the download queue persists its head (`src/backend/downloadmanager/downloadqueue.ts:300` `initQueue`), so the title reads `queued` until the boot's 5-second `initQueue(true)` (`src/backend/sidecar/appShellFlowRegistration.ts:698`) resumes it (for a non-Steam head the startup defer branch `downloadqueue.ts:326-351` does not apply), after which it reads `installing`. `MainButton.tsx:186-193` renders `queued` as "Remove from Queue" and `:262-268` renders `installing` as the Pause/cancel label; the Steam-only "Resume Install" branch (`:280-294`) never applies to Epic, and `GameStatus.tsx:186-187` shows `<percent>% [<bytes>] <eta>` once a progress line has a percent. No resume-specific label exists for Epic, so the scored observable stays the resumed install's percent starting above 0 |
| 2 | Play | the footer Play button of an installed title (`MainButton.tsx`); the per-game log and `timestamp.json` are read after the game exits |
| 2 | uninstall | the Install tab's Danger zone, "Uninstall…" (`InstallTab/DangerZone.tsx`, shown only while `gates.uninstall.show`), which opens `UninstallModal`; hidden or disabled while the title plays or another long action runs, so the title is closed first |
| 3 | update and its badge | the Install tab's Version row (`InstallTab/VersionRow.tsx:101-112`): the Update button shows while `gates.update.show`, and the "update available" text is the `fact__value--warning` span at `:121-127`, replaced by "up to date" when cleared |
| 3 | repair | the same row's Verify button (`VersionRow.tsx:88-98`), which calls `repair(appName, runner)`; it reads "Verifying…" while it runs |
| 3 | move | the Install tab's Location row, "Move…" (`InstallTab/LocationRow.tsx:78-90`), shown while `gates.move.show`, opening a folder chooser; it reads "Moving…" while it runs and shows "Move failed" with Retry otherwise |
| 3 | import | the footer Install button's ▾ caret, "Locate existing installation…" (`actions/installCaret.ts`, shown for a NOT installed title whose store has `winePrefixToolsAvailable`, which the Epic store has), opening `openInstallGameModal({ action: 'import' })` at `MainButton.tsx:457`, which renders `ImportDialog`; it is unmounted while the title is installing, queued or importing. "Wrong folder?" (`LocationRow.tsx:94-110`) is a different action (set the folder of an installed title) and the item does not use it |
| 4 | sign out | the Login screen's Epic tile (`Login/index.tsx:428-457`, `class="epic"`, `logoutAction={epic.logout}`, `:440`); the logout control shows only while the tile reads connected, and `Runner`'s `handleLogout` (`Login/components/Runner/index.tsx:88`) runs it (`src/frontend/state/authState.ts:370`, `window.api.logoutLegendary()`, then the sidecar handler `runnerAuthFlowRegistration.ts:208` and the Rust chain in Test 3) and shows the logout-failure dialog if it throws (a rejected Rust sign-out rejects the handler, `:204-207`) |
| 4 | sign in | the same tile reads "Epic Games Login" once signed out and `primaryLoginAction={() => openLoginOverlay('legendary')}` opens the login window; the "Alternative Login Method" tile (`SIDLogin`) is a different path the item does not use |
| 4 | EOS install, check, remove | Settings, Store Settings, the Epic tab (`StoreSettings/index.tsx:86-89` renders `EgsSettings` then `EosOverlay`): Install (`EosOverlay.tsx:452`, confirm dialog `confirmInstallEosOverlay`), Check for updates (`:383`, shown while the installed and latest versions match), Update (`:404`), Remove (`:440`, confirm dialog); the buttons swap on state, so Remove is reachable only while the overlay reads installed. Each channel is a native Rust handler (91.2-31): `getEosOverlayStatus` `src-tauri/src/native_router.rs:761`, `getLatestEosOverlayVersion` `:768`, `updateEosOverlayInfo` `:770`, `installEosOverlay` `:771`, `removeEosOverlay` `:772`, over `gamelib-legendary/src/eos.rs` (install `:222`, update_info `:344`, remove `:363`); the renderer calls install at `EosOverlay.tsx:154` and remove, with `true`, at `:201`. The per-game toggle at `:422` is Windows-gated and the item does not use it |
| 5, 6 | the operator's network toggle and terminal | outside the app (the Wi-Fi menu or `networksetup`), so there is no UI to trace |

## Golden-invisible coverage

Every behaviour the goldens cannot capture is mapped to the item that carries it.

| Behaviour invisible to goldens | Item | Where it is carried |
|---|---|---|
| the Keychain ACL surviving a signed-over-signed upgrade, and no new prompt at boot (FND-07) | item 1, first launch | matching identities, P8, `keychain-1.log` and the screen recording |
| Epic's live servers, token refresh and the real library of a real account on a real machine | items 1 and 2 | the library comparison against P4 and the game starting from Play |
| a `kill -9` mid-install and the resume | item 1 | N4, the kill step in the run order, `legendary/tmp` before and after, and the Install action continuing from a non-zero percent |
| the WKWebView cookie jar on sign-out and sign-in (the login window's session is independent of the app-side store) | item 4 | the census before and after counts, the credential form as the positive observable, and the library loading after sign-in |
| CrossOver launch of a Windows Epic title | item 2 | N3, P6, and the per-game log's header and output |
| the macOS EOS overlay install from Epic's CDN and its removal | item 4 | the panel text and the Install, check and Remove steps in Store Settings; the in-game overlay on macOS is out of scope (D-07) |
| the real network-down failure output | item 5 | the live capture, replacing the synthetic case (D-04) |
| the real signed 91.2 build over the latest signed build: user state, install records and settings survive | all items | `## Builds under test` and the run order |

## Required literals

Sinks are `gamelib.log` (`~/Library/Logs/GameLib/gamelib.log`, archived per launch as `gamelib-launch-N.log`) unless stated; a signed
build has no terminal. Every row below was CONDITIONAL at authoring (`105710eb4`, when the emitters were TypeScript) and was resolved
by plan 91.2-31 against the code at `1a9c98e22e`, the head the signed v0.15.4 build carries (`9860aa25c0` adds one version-bump
commit touching no file under `src`, `src-tauri/src` or `src-tauri/crates`; `git diff --name-only 1a9c98e22e 9860aa25c0` lists
package.json, public/changelog.json, src-tauri/Cargo.lock, src-tauri/Cargo.toml and src-tauri/tauri.conf.json). No emitter file
changed between the two heads, so no row needed a second look (D-39 would re-check only rows whose emitter file a rebuild
touched). The full table, with the sink chain, is `91.2-VALIDATION.md` "## Contract re-check (91.2 build head)". Status words: REACHABLE
(the row holds as written), REACHABLE as amended (reachable, but the Rust words or the condition differ; the amended text is
given), IMPOSSIBLE (no emitter, or, for D3 and D5, an emitter no caller reaches; amended, never scored). Rows D3 and D5 are IMPOSSIBLE, amended at gate time (91.2-26 Task 3, operator decision 2026-12-11); no other row is. Rows C1 to C14 are the original fourteen in order;
rows D1 to D5 are D-53's five literals, checked by Claude from the archived app log with no new operator item. A missing required
literal fails the item it belongs to (D-39 applies); a present ABSENT-literal fails it too. A line is "all of the text between the
backticks", counts only, never a path or a name beyond the title and appName already named.

| Row | Literal | Emitter at the build head | Sink | Status |
|---|---|---|---|---|
| C1 | the install progress line `Progress for <title>: <percent>%/<bytes>/<eta> Down: <n>MB/s / Disk: <n>MB/s` (counts only; before a percent is known the middle part is `<bytes>/<eta>`) | `src-tauri/crates/gamelib-legendary/src/progress_sink.rs:96-97` (`ctx.log(Level::Info, &line)`); built at `src-tauri/crates/gamelib-legendary/src/parse/progress.rs:246-257` | `gamelib.log` as `[Legendary]` | REACHABLE |
| C2 | the install-finished line `Finished installing <appName>` (Info, only when the install ended `done`; an error logs `Failed to install <appName>: <error>` instead; the runner's prefix is `Installing <appName>: <command>`) | `src-tauri/crates/gamelib-legendary/src/game/install.rs:242` (the Epic title; `:322` is the third-party add), runner prefix at `:187` and `:209` | `gamelib.log` as `[Legendary]` | REACHABLE |
| C3 | the update-finished line `Finished updating <appName>` (Info, only for a `done` update; runner line `Updating <appName>: <command>`) | `src-tauri/crates/gamelib-legendary/src/game/update.rs:111`, runner prefix at `:86` | `gamelib.log` as `[Legendary]` | REACHABLE (item 3's update half is `blocked` for N5 `none`, D-36, so this row is not scored live) |
| C4 | the repair line `Finished repairing <appName>` (Info, only when the run had no error and was not aborted; runner line `Repairing <appName>: <command>`) | `src-tauri/crates/gamelib-legendary/src/game/repair.rs:68` (condition `:61-69`), runner prefix at `:49` | `gamelib.log` as `[Legendary]` | REACHABLE |
| C5 | the move lines: start `Moving <title> to <path>` (the literal text `<path>`, no real path) under `[Legendary]`; finish `Finished Moving <title>` under `[Backend]`; a refused or failed old-folder delete is `Left the old install folder in place: <category>` (Warning, `[Backend]`; that line is the failure the D-30 refusal produces and is not expected in a passing move) | start `src-tauri/crates/gamelib-legendary/src/game/move_install.rs:117`; finish `src-tauri/crates/gamelib-launch/src/move_install.rs:610` (rsync/mv path) and `:696` (robocopy path); refusal `src-tauri/crates/gamelib-launch/src/move_install.rs:442` | `gamelib.log` through the move sink `CtxMoveSink::log` (`game/move_install.rs:49-50`, `ctx.log_as(prefix, ...)`) | REACHABLE as amended (the finish and refusal lines carry the `Backend` prefix: scan for the text, not for `[Legendary]`) |
| C6 | the import line `Importing <appName>.` (Info) | `src-tauri/crates/gamelib-legendary/src/game/import.rs:50` | `gamelib.log` as `[Legendary]` | REACHABLE |
| C7 | the uninstall line `Uninstalling <appName>: <command>` through the runner line (a failed run adds `Failed to uninstall <appName>: <error>`) | `src-tauri/crates/gamelib-legendary/src/game/uninstall.rs:88` (runner prefix), `src-tauri/crates/gamelib-launch/src/runner/call_runner.rs:1083` | `gamelib.log` as `[Legendary]` | REACHABLE |
| C8 | the sign-out census lines, `Legendary logout: cleared storage — localStorage=<n>, sessionStorage=<n>, indexedDB=<n>, caches=<n>, serviceWorkers=<n>` and `Legendary logout: cleared <n> <host> cookie(s) (measured post-removal delta) — cookie census before(...) after(...)` (Info, counts only, never a cookie name or value; the dash is U+2014) | `src-tauri/crates/gamelib-legendary/src/auth/wipe.rs:120` (storage) and `wipe.rs:277` (cookie census per host); the Rust emitter, so README section 7 is met | `gamelib.log` as `[Legendary]` | REACHABLE |
| C9 | the sign-out verification lines, `Legendary logout: Epic cookie clear removed <n> cookie(s) across <n> Epic-owned domain(s) — <host>=<n>, ...` and `Legendary logout: post-clear verification — <n> Epic-owned cookie(s) remain across <n> domain(s) — <host>=<n>, ...` (Info; item 4 scores the first `<n>` of the second as 0) | `src-tauri/crates/gamelib-legendary/src/auth/wipe.rs:291` (clear removed) and `wipe.rs:370` (post-clear verification) | `gamelib.log` as `[Legendary]` | REACHABLE as amended (the second line is written only when every host's jar read was trustworthy; otherwise `wipe.rs:356` logs `post-clear verification COULD NOT CONFIRM the jar for <n> of <n> domain(s) — ...` as a Warning and the sign-out fails, which scores as a failure and never as `0 remain`) |
| C10 | the EOS install line `Installing EOS Overlay: <command>` and the EOS update-info line `Updating EOS Overlay information: <command>` through the runner line | install `src-tauri/crates/gamelib-legendary/src/eos.rs:290`; update-info `eos.rs:351` | `gamelib.log` as `[Legendary]` | REACHABLE as amended (the update-info line is written only while the overlay is installed: `eos.rs:345-347` returns before the run when it is not, so the Check-for-updates step must follow the install) |
| C11 | the EOS remove line `EOS Overlay removed` (Info, written only when the `eos-overlay remove -y` run had no error and was not aborted) | `src-tauri/crates/gamelib-legendary/src/eos.rs:385` (condition `:384-386`) | `gamelib.log` as `[Legendary]` | REACHABLE as amended (the contract named no text; the line to scan for is `EOS Overlay removed`) |
| C12 | `EOS Overlay removal refused` (must be ABSENT in item 4's remove; the presence case logs, so absence is evidence) | `src-tauri/crates/gamelib-legendary/src/eos.rs:368-372` (Warning, logged whenever `confirmed != Some(&Value::Bool(true))`); the renderer sends the literal `true` (`src/frontend/screens/Settings/sections/StoreSettings/EosOverlay.tsx:201`) and the native handler `eos_remove` reads it (`src-tauri/src/legendary_native.rs:401-402`, handler `:422`) | `gamelib.log` as `[Legendary]` | REACHABLE |
| C13 | `keychain-N.log`: zero SecurityAgent prompt events for a GameLib process in launch 1 (absence is evidence: the predicate can fail) | the operating system, not GameLib; the capture command in `## Evidence capture` is byte-identical to the 94 gate's (`94-HUMAN-UAT.md:488`) and the 85 and 86 gates' (`86-HUMAN-UAT.md:99`); the 86 gate recorded a real `displaying keychain prompt` in the 85 baseline launch (`86-HUMAN-UAT.md:247`) and the 94 gate's capture on the signed v0.15.2 build is the later use (`94-HUMAN-UAT.md:441`, CONFIRMED) | `$S/keychain-1.log` (`/usr/bin/log stream`) | REACHABLE |
| C14 | `store frame rejected` and `refused a store write:` (each must be ABSENT; both presence cases log) | `src-tauri/src/store_dispatch.rs:460` (`WARN: store frame rejected: <reason>`, through `shell_log` wired at `:772`) and `src-tauri/src/store_native.rs:423` (`WARN: native <channel> refused a store write: <kind>`, `shell_log_detail`) | `gamelib.log` as `[Shell]` | REACHABLE |
| D1 | `legendary library mirror: full frame sent` (Info; exactly one after the sidecar READY line, item 1's first launch) | `src-tauri/crates/gamelib-legendary/src/mirror.rs:62` (`FULL_FRAME_LOG`) and `:399-409` (the writer); trigger: the shell on READY, `src-tauri/src/sidecar.rs:450`, then `src-tauri/src/legendary_dispatch.rs:654-663`, then `mirror::resend_full` (`mirror.rs:473-483`) | `gamelib.log` as `[Legendary]` | REACHABLE as amended (the line carries `rev=<n> games=<n>` after the words, counts only; "exactly one" holds for an idle library: a second full frame is logged only if the 64-frame queue overflows into a resend-full, `mirror.rs:320-323`, or the sidecar sends READY again, so the gate scans for lines after the READY line and reads a second as a finding, not a defect of the count). Re-checked at `db0b192fdf` (91.2-26 Task 3), because the D-39 rebuild's `8e72dc74a3` touched `mirror.rs`: `FULL_FRAME_LOG` now `:63`, the writer `:408`, `resend_full` `:478`, the trigger `legendary_dispatch.rs:661`; the row holds |
| D2 | `legendary library mirror: snapshot timeout` (must be ABSENT in item 1's first launch; the sibling presence cases are the same line with `error` and `malformed`) | `src/backend/storeManagers/legendary/mirror/LegendaryLibraryMirror.ts:272` (`logInfo`, the answer word is appended; `LEGENDARY_LIBRARY_PULL_BOUND_MS` is 5000 at `:245`), run at boot by `src/backend/sidecar/bootstrap.ts:2447` (`hydrateLegendaryLibraryMirror`) and answered by the Rust op `legendary_library_snapshot` (`src-tauri/src/legendary_dispatch.rs:570-571`); surviving TypeScript, not Rust | the sidecar's `logInfo` as a `kind:"log"` frame (`src-tauri/src/sidecar.rs:379-391`) into `gamelib.log` as `[Legendary]` | REACHABLE (absence is evidence: the timeout case logs) |
| D3 | `isLoggedIn answered on the native path` (Info, once per boot) | `src-tauri/src/legendary_native.rs:31` (`IS_LOGGED_IN_NOTE`), logged by `noting_first_answer` at `:45-60` (the call at `:56`); handler `is_logged_in` at `:86`, registered at `src-tauri/src/native_router.rs:741`; the sidecar registers no `isLoggedIn` handler (`src/backend/sidecar/runnerAuthFlowRegistration.ts:9-10`) | `gamelib.log` as `[Legendary]` | IMPOSSIBLE (amended 2026-12-11, operator decision on gap G-91-1-D3D5; never scored): the emitter and the router registration exist, but nothing in the app calls the channel (no renderer, preload consumer or sidecar caller at `db0b192fdf`), so no gesture reaches it; 0 in launches 1 to 5. 91.2-31's REACHABLE covered the emitter, not a caller. The dead channel's cleanup is a todo |
| D4 | `getUserInfo answered on the native path` (Info, once per boot, after a successful answer; a signed-out account answers `null`, which still counts) | `src-tauri/src/legendary_native.rs:32` (`GET_USER_INFO_NOTE`), same helper; handler `get_user_info` at `:135`, registered at `native_router.rs:746`; the sidecar leaves it unregistered (`src/backend/sidecar/settingsFlowRegistration.ts:39` and `:252`) | `gamelib.log` as `[Legendary]` | REACHABLE |
| D5 | `getEpicGamesStatus answered on the native path` (Info, once per boot, after a successful answer) | `src-tauri/src/legendary_native.rs:33` (`GET_EPIC_GAMES_STATUS_NOTE`), same helper; handler `get_epic_games_status` at `:177`, registered at `native_router.rs:749`; the sidecar leaves it unregistered (`runnerAuthFlowRegistration.ts:9-10`) | `gamelib.log` as `[Legendary]` | IMPOSSIBLE (amended 2026-12-11, operator decision on gap G-91-1-D3D5; never scored): the emitter and the router registration exist, but nothing in the app calls the channel (no renderer, preload consumer or sidecar caller at `db0b192fdf`), so no gesture reaches it; 0 in launches 1 to 5. 91.2-31's REACHABLE covered the emitter, not a caller. The dead channel's cleanup is a todo |

The Required-literal rows an item scores: item 1 scores C13, C14, D1, D2, D4 and C1 (the resumed install's progress line; D3 and D5 are IMPOSSIBLE); item 2 scores C1, C2
and C7; item 3 scores C4, C5 and C6 (C3 is not scored while N5 is `none`); item 4 scores C8, C9, C10, C11 and C12.

## Withdrawn from live scoring

- Windows and Linux legendary output, and every Windows and Linux behaviour of install, move (`robocopy`), launch and the sign-out
  hidden-window sweep: no live gate is claimed here (D-19). The golden replay of Mac captures with paths rewritten (D-05) is
  the proof, and the real-output check rides with Phase 99.
- The per-game EOS enable and disable on the Windows registry and the Linux Wine prefix, and the launch argv and env with the
  overlay on: goldens only (D-06, D-28). The per-game toggle is Windows-gated in the renderer (`EosOverlay.tsx:422`).
- The in-game EOS overlay: Phase 99 (D-06). The in-game overlay on macOS wine prefixes is a new capability and out of scope
  (D-07, `2026-11-27-eos-overlay-in-game-on-macos-wine-prefixes.md`).
- Three-OS CI: owed, because nothing is pushed in the overnight run (D-32b). The plans run the local cargo and vitest equivalents.
- The Epic status page outage shapes beyond `operational`: pinned by a labelled synthetic fixture and the `deltas.json` entry
  (D-27), because a live capture can only show `operational`.

## Evidence capture

The dual-sink standard (`.claude/skills/spike-findings-gamelib/references/live-gate-contract-authoring.md` Section 3), adapted to a
signed app launched from `/Applications`. A signed release build has no `pnpm tauri:dev` terminal, so there is no `terminal.log` sink
and nothing below asks for one: every shell and sidecar line reaches `~/Library/Logs/GameLib/gamelib.log` (shell lines as `[Shell]`,
sidecar lines as `[Backend]`, Rust crate diagnostics under a mapped prefix), a game's own output reaches its per-game log
`~/Library/Logs/GameLib/games/<appName>_legendary/launch.log`, and the sidecar's `console.*` and stderr reach nothing. The transcript is
`$S/notes.log`, which the operator and runner write by hand.

- One session directory (P1), created once, never reused across runs. Captures stay under `/tmp`, are never committed, and each
  result carries `~` paths, hashes, counts and status words only. No capture ever holds a token, an account id, a display name, an
  email, an exchange code or a cookie value; the census is scored by counts, and `user.json` is never copied (P3).
- The transcript is appended, never truncated: every write to `$S/notes.log` is `tee -a`, never a bare `tee` and never `>`.
- Before each launch write the delimiter, exactly, as its own command:
  `echo "=== GATE LAUNCH ${N} — $(date -u +%Y-%m-%dT%H:%M:%SZ) ===" | tee -a "$S/notes.log"`
  (find the sections again with `grep -n '^=== GATE LAUNCH' "$S/notes.log"`). `N` counts launches of the Phase 91.2 build from 1,
  including every relaunch and the reopen after the `kill -9`.
- Keychain capture, running across the whole of each launch, started before the app is opened and stopped after it quits (use
  `/usr/bin/log`, because zsh's `log` is a builtin):
  `/usr/bin/log stream --info --predicate 'process == "SecurityAgent" OR subsystem == "com.apple.securityd"' > "$S/keychain-${N}.log" &`
  with its start and stop times written to `notes.log`. Item 1 scores `keychain-1.log`; the others are kept as evidence. A screen
  recording (macOS Screen Recording) runs across launch 1 and is saved under `$S`.
- One app instance, asserted before each launch (P2). Launch with `open -a /Applications/GameLib.app`. After the window appears record
  the instance count with the reaper excluded: `ps -axo pid,ppid,args | grep 'GameLib.app/Contents/MacOS/gamelib-shell' | grep -v --
  '--gamelib-reaper' | grep -v grep` must print exactly one line; write its pid to `"$S/shell-pid-${N}.txt"` and echo it into
  `notes.log`. If the count is not 1 the launch is ABORTED and re-run: its evidence is not scorable. The pid written is the one item
  1's `kill -9` targets.
- After each launch quits, and BEFORE the next launch starts, archive the logs while they exist: `cp ~/Library/Logs/GameLib/gamelib.log
  "$S/gamelib-launch-${N}.log"` and, if `gamelib.log.old` exists, `cp ~/Library/Logs/GameLib/gamelib.log.old
  "$S/gamelib-old-after-launch-${N}.log"`. The next launch's first write renames `gamelib.log` to `gamelib.log.old`. Before the first
  91.2 launch also copy the base build's `gamelib.log` and `.old` into `$S` as `preexisting-gamelib.log` and
  `preexisting-gamelib.log.old`. Also archive each title's per-game log after every launch of it and before the next:
  `cp ~/Library/Logs/GameLib/games/<appName>_legendary/launch.log "$S/game-<appName>-launch-${N}.log"` (and `launch.log.old` the same way
  if present), and always before an uninstall.
- Every result records the launch ordinal that covered it, so a reader can find its `gamelib-launch-N.log`, its `notes.log` section and
  its `keychain-N.log`.
- A game's own output and the profile's state are evidence by `shasum -a 256`, `ls -la`, entry counts and key counts recorded in
  `notes.log`, never by a paste of content. The EOS panel's version text is written as the version string only.
- Closing inventory, at session end: `ls -la "$S/"` and `wc -l "$S"/*`, recorded in the result of the last item run, then a second
  listing of `ls -la ~/Library/Logs/GameLib/games/` and each named title's install folder compared with `"$S/p3/listings-before.txt"`, a
  list of EVERY file or folder the gate created (the N1 and N4 installs, the moved folder, the `import-src` copy, the EOS overlay if it
  was left installed), and the restore of P3 for whatever the operator chooses to restore, with the post-restore `shasum -a 256` against
  the `p3` copies. The captures hold account data and paths, stay under `$S` and are deleted by the operator after Phase 91 is verified.
